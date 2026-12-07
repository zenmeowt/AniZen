//! Experimental read-only ReAnime metadata adapter. Routes are community-observed,
//! not a documented or verified .cz API. No verification or encryption bypass.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::time::Duration;
use url::Url;

const BASE: &str = "https://reanime.cz";
#[derive(Clone, Debug)]
pub struct Anime {
    pub slug: String, pub title: String, pub cover: Option<String>, pub banner: Option<String>,
    pub description: String, pub meta: String,
}
#[derive(Clone, Debug)]
pub struct Episode { pub number: String, pub title: String }
#[derive(Clone, Debug)]
pub struct Details { pub anime: Anime, pub episodes: Vec<Episode> }

fn request(path: &str, query: &[(&str, &str)]) -> Result<Value> {
    let mut url = Url::parse(&format!("{BASE}{path}"))?;
    url.query_pairs_mut().extend_pairs(query.iter().copied());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15))).max_redirects(0).build().into();
    let mut response = agent.get(url.as_str()).header("Accept","application/json")
        .header("User-Agent","AniZen/0.2 (desktop metadata client)").call()
        .with_context(|| format!("ReAnime {path} request failed"))?;
    ensure!(response.status().is_success(), "ReAnime {path} returned HTTP {}; redirects are not followed", response.status());
    let raw = response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string()
        .with_context(|| format!("Reading ReAnime {path} response failed"))?;
    serde_json::from_str(&raw).with_context(|| format!("ReAnime {path} returned non-JSON data"))

}
// Only try an alternate metadata route when the original is explicitly absent.
// Never retry an access denial, verification challenge, rate limit or TLS error.
fn missing_route(error: &anyhow::Error) -> bool {
    matches!(error.downcast_ref::<ureq::Error>(), Some(ureq::Error::StatusCode(404 | 410)))
}
fn request_compatible(primary: &str, alternative: &str, query: &[(&str, &str)]) -> Result<Value> {
    match request(primary, query) {
        Err(error) if missing_route(&error) => request(alternative, query),
        other => other,
    }
}
fn slug_valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().chars().take(3000).collect()
}
fn title(v: &Value) -> String {
    let t = &v["title"];
    for field in [t, &t["english"], &t["romaji"], &t["native"]] {
        let s = string(field); if !s.is_empty() { return s; }
    }
    "Untitled".into()
}
pub fn allowed_artwork(u: &Url) -> bool {
    u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
        && u.port().is_none()
        && matches!(u.host_str(), Some("reanime.cz" | "s4.anilist.co" | "image.tmdb.org"))
}
fn artwork(s: &str) -> Option<String> {
    Url::parse(s).ok().filter(allowed_artwork).map(|u|u.to_string())
}
fn parse_anime(v: &Value) -> Option<Anime> {
    let slug=string(&v["anime_id"]);
    if !slug_valid(&slug) { return None; }
    let c=&v["cover_image"];
    let cover=[&c["large"],&c["medium"],&c["extra_large"],c].into_iter()
        .filter_map(Value::as_str).find_map(artwork);
    let banner=v["banner_image"].as_str().and_then(artwork);
    let description=string(v.get("description").or_else(||v.get("synopsis")).unwrap_or(&Value::Null));
    let mut meta=Vec::new();
    for k in ["format","status"] { let s=string(&v[k]); if !s.is_empty(){meta.push(s.replace('_'," "));} }
    if let Some(year)=v["season_year"].as_u64(){meta.push(year.to_string());}
    if let Some(score)=v["average_score"].as_f64().filter(|s|*s>0.0 && *s<=100.0){meta.push(format!("★ {:.1}",score/10.0));}
    Some(Anime{slug,title:title(v),cover,banner,description,meta:meta.join("  ·  ")})
}
fn parse_list(data: &Value) -> Result<Vec<Anime>> {
    let rows=data.as_array().or_else(||data["results"].as_array()).or_else(||data["data"].as_array())
        .context("ReAnime catalog response format changed")?;
    let mut seen=std::collections::HashSet::new();
    Ok(rows.iter().filter_map(parse_anime).filter(|a|seen.insert(a.slug.clone())).take(60).collect())
}
pub fn search(query: &str) -> Result<Vec<Anime>> {
    ensure!(!query.trim().is_empty() && query.chars().count()<=150, "Enter a search query of 1–150 characters");
    parse_list(&request_compatible("/api/v1/search", "/api/search", &[("q",query.trim()),("limit","48")])?)
}
pub fn trending() -> Result<Vec<Anime>> {
    // Popularity-ranked catalog, not an unsupported time-window trending chart.
    parse_list(&request("/api/v1/search",&[("sort","popularity_desc"),("limit","36"),("offset","0")])?)
}
pub fn latest() -> Result<Vec<Anime>> {
    parse_list(&request("/api/v1/home/latest-aired",&[("limit","12")])?)
}
pub fn details(slug: &str) -> Result<Details> {
    ensure!(slug_valid(slug), "Invalid anime identifier");
    let raw=request(&format!("/api/v1/anime/{slug}"),&[])?;
    let anime=parse_anime(raw.get("data").unwrap_or(&raw)).context("Unrecognized anime detail")?;
    let raw=request_compatible(&format!("/api/v1/anime/{slug}/episodes"), &format!("/api/episodes/{slug}"), &[("limit","2000")])?;
    let rows=raw.as_array().or_else(||raw["data"].as_array()).or_else(||raw["episodes"].as_array()).context("Unrecognized episode list")?;
    let mut seen=std::collections::HashSet::new();
    let mut episodes:Vec<Episode>=rows.iter().filter_map(|v|{
        let n=&v["episode_number"]; let number=if n.is_number(){n.to_string()}else{string(n)};
        let x=number.parse::<f64>().ok()?;
        if !x.is_finite() || x<0.0 || !seen.insert(number.clone()) {return None;}
        Some(Episode{number,title:string(&v["title"])})
    }).collect();
    episodes.sort_by(|a,b|a.number.parse::<f64>().unwrap().total_cmp(&b.number.parse::<f64>().unwrap()));
    ensure!(!raw["pagination"]["hasNextPage"].as_bool().unwrap_or(false) && !raw["pagination"]["has_next_page"].as_bool().unwrap_or(false),"Episode list is paginated; provider needs updating");
    Ok(Details{anime,episodes})
}
pub fn slug_from_link(link: &str) -> Result<String> {
    let u=Url::parse(&crate::store::reanime_url(link)?)?;
    let mut p=u.path_segments().context("Invalid title link")?;
    ensure!(matches!(p.next(),Some("anime"|"watch")),"Not a ReAnime title link");
    let s=p.next().context("Missing title identifier")?;
    ensure!(slug_valid(s),"Invalid title identifier");
    Ok(s.into())
}
pub fn link(slug:&str)->String{format!("{BASE}/anime/{slug}")}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_catalog() {
        let v=serde_json::json!({"results":[{"anime_id":"valid-1","title":{"english":"Example"}},{"anime_id":"../invalid","title":"Bad"}]});
        let a=parse_list(&v).unwrap();assert_eq!(a.len(),1);assert_eq!(a[0].title,"Example");
    }
    #[test] fn fallback_only_for_missing_routes() {
        for code in [404,410,403,429,500] {
            let error = anyhow::Error::new(ureq::Error::StatusCode(code)).context("metadata request failed");
            assert_eq!(missing_route(&error), code == 404 || code == 410);
        }
    }
    #[test]
    #[ignore = "requires live ReAnime network access"]
    fn live_metadata_smoke() {
        let trending = trending();
        let latest = latest();
        let search = search("Naruto");
        println!("Latest: {}", match &latest { Ok(v) => format!("{} titles",v.len()), Err(e) => format!("{e:#}") });
        println!("Trending: {}", match &trending { Ok(v) => format!("{} titles",v.len()), Err(e) => format!("{e:#}") });
        println!("Search: {}", match &search { Ok(v) => format!("{} titles",v.len()), Err(e) => format!("{e:#}") });
        assert!(trending.is_ok_and(|v| !v.is_empty()), "Live trending metadata unavailable");
        assert!(search.is_ok_and(|v| !v.is_empty()), "Live search metadata unavailable");
        assert!(latest.is_ok_and(|v| !v.is_empty()), "Live latest metadata unavailable");
    }
    #[test] fn artwork_allowlist(){
        assert!(artwork("https://s4.anilist.co/file/cover.jpg").is_some());
        assert!(artwork("https://image.tmdb.org/t/p/w500/cover.jpg").is_some());
        assert!(artwork("http://s4.anilist.co/cover.jpg").is_none());
        assert!(artwork("https://s4.anilist.co.evil.test/cover.jpg").is_none());
    }
    #[test] fn checks_links(){
        assert_eq!(slug_from_link("https://reanime.cz/watch/example-1?ep=1").unwrap(),"example-1");
        assert!(slug_from_link("https://example.com/watch/example-1").is_err());
    }
}
