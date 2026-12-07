//! Experimental read-only ReAnime metadata adapter. Routes are community-observed,
//! not a documented or verified .cz API. No verification or encryption bypass.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::time::Duration;
use url::Url;

const BASE: &str = "https://reanime.cz";
#[derive(Clone, Debug)]
pub struct Anime { pub slug: String, pub title: String, pub cover: Option<String>, pub description: String }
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
        .context("ReAnime metadata unavailable; retry or check source availability")?;
    ensure!(response.status().is_success(), "ReAnime metadata request was not successful");
    let raw = response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string()?;
    serde_json::from_str(&raw).context("ReAnime returned an unexpected response instead of JSON")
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
fn parse_anime(v: &Value) -> Option<Anime> {
    let slug=string(&v["anime_id"]);
    if !slug_valid(&slug) { return None; }
    let c=&v["cover_image"];
    let cover=[&c["extra_large"],&c["large"],&c["medium"]].into_iter()
        .filter_map(Value::as_str).filter_map(|s| Url::parse(s).ok())
        .find(|u|u.scheme()=="https" && u.username().is_empty() && u.password().is_none()
            && u.host_str().is_some_and(|h|h=="reanime.cz" || h.ends_with(".anilist.co") || h=="s4.anilist.co"))
        .map(|u|u.to_string());
    let description=string(v.get("description").or_else(||v.get("synopsis")).unwrap_or(&Value::Null));
    Some(Anime{slug,title:title(v),cover,description})
}
fn parse_list(data: &Value) -> Result<Vec<Anime>> {
    let rows=data.as_array().or_else(||data["results"].as_array()).or_else(||data["data"].as_array())
        .context("ReAnime catalog response format changed")?;
    let mut seen=std::collections::HashSet::new();
    Ok(rows.iter().filter_map(parse_anime).filter(|a|seen.insert(a.slug.clone())).take(60).collect())
}
pub fn search(query: &str) -> Result<Vec<Anime>> {
    ensure!(!query.trim().is_empty() && query.chars().count()<=150, "Enter a search query of 1–150 characters");
    parse_list(&request("/api/v1/search",&[("q",query.trim()),("limit","48")])?)
}
pub fn trending() -> Result<Vec<Anime>> {
    parse_list(&request("/api/top/anime",&[("period","week"),("limit","48")])?)
}
pub fn details(slug: &str) -> Result<Details> {
    ensure!(slug_valid(slug), "Invalid anime identifier");
    let raw=request(&format!("/api/v1/anime/{slug}"),&[])?;
    let anime=parse_anime(raw.get("data").unwrap_or(&raw)).context("Unrecognized anime detail")?;
    let raw=request(&format!("/api/v1/anime/{slug}/episodes"),&[("limit","2000")])?;
    let rows=raw["data"].as_array().context("Unrecognized episode list")?;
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
    #[test] fn checks_links(){
        assert_eq!(slug_from_link("https://reanime.cz/watch/example-1?ep=1").unwrap(),"example-1");
        assert!(slug_from_link("https://example.com/watch/example-1").is_err());
    }
}
