#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
mod mpv;
mod provider;
mod store;
// The upstream player exposes optional performance counters; AniZen keeps them disabled.
mod perf {
    pub static MPV_RENDER_US: std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
    pub static MPV_FRAMES: std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
    pub fn on()->bool{false}
    pub fn add(_: &std::sync::atomic::AtomicU64,_:u64){}
}
use gpui_kit::*;
use gpui_kit::prelude::*;
use gpui_kit::component::{button::Button,input::{Input,InputState}};
use std::sync::Arc;
use std::time::{Duration,Instant};
use provider::{Anime,Details};
use store::{Entry,Store};
use mpv::{Mpv,MpvEvent,PropValue};
use anyhow::{Result,ensure,Context as _};

#[derive(Clone,Copy,PartialEq,Eq)]
enum Page{Discover,Details,Watchlist,Favorites,History,Player,Settings}
impl Page {
    fn label(self)->&'static str {match self{Self::Discover=>"Discover",Self::Details=>"Anime details",Self::Watchlist=>"Watchlist",Self::Favorites=>"Favorites",Self::History=>"History",Self::Player=>"Player",Self::Settings=>"Settings"}}
}
enum Catalog { List(Vec<Anime>), Detail(Details) }
struct AniZen {
    page:Page, store:Option<Store>, entries:Vec<Entry>, search:Entity<InputState>, media:Entity<InputState>,
    results:Vec<Anime>, details:Option<Details>, status:String, loading:bool, request:u64,
    engine:Option<Arc<Mpv>>, frame:Option<Arc<RenderImage>>, old_frame:Option<Arc<RenderImage>>,
    key:Option<String>, media_title:String, pending_resume:Option<f64>, position:f64, duration:f64,
    paused:bool, speed:f64, subtitles:bool, last_saved:Instant, selected_episode:Option<String>,
    full:bool,
}
impl AniZen {
    fn new(window:&mut Window,cx:&mut Context<Self>)->Self{
        let (store,status)=match Store::local(){Ok(s)=>(Some(s),String::new()),Err(e)=>(None,e.to_string())};
        let mut app=Self{page:Page::Discover,store,entries:vec![],search:cx.new(|cx|InputState::new(window,cx).placeholder("Search anime titles")),media:cx.new(|cx|InputState::new(window,cx).placeholder("Local video path or authorized HTTPS media URL")),results:vec![],details:None,status,loading:false,request:0,engine:None,frame:None,old_frame:None,key:None,media_title:String::new(),pending_resume:None,position:0.,duration:0.,paused:true,speed:1.,subtitles:true,last_saved:Instant::now(),selected_episode:None,full:false};
        app.reload(); app.fetch(None,None,cx); app
    }
    fn reload(&mut self){if let Some(s)=&self.store{match s.entries(){Ok(v)=>self.entries=v,Err(e)=>self.status=e.to_string()}}}
    fn db(&mut self,f:impl FnOnce(&Store)->Result<()>,msg:&str){self.status=match &self.store{Some(s)=>match f(s){Ok(())=>msg.into(),Err(e)=>e.to_string()},None=>"Local storage unavailable".into()};self.reload();}
    fn fetch(&mut self,query:Option<String>,slug:Option<String>,cx:&mut Context<Self>){
        self.request+=1;let generation=self.request;self.loading=true;self.status="Loading ReAnime metadata…".into();
        self.page=if slug.is_some(){self.details=None;self.selected_episode=None;Page::Details}else{self.results.clear();Page::Discover};
        let (tx,rx)=futures::channel::oneshot::channel();
        std::thread::spawn(move||{
            let result=match (slug,query){(Some(s),_)=>provider::details(&s).map(Catalog::Detail),(_,Some(q))=>provider::search(&q).map(Catalog::List),_=>provider::trending().map(Catalog::List)};
            let _=tx.send(result);
        });
        cx.spawn(async move |this,cx|{
            let result=rx.await;
            let _=this.update(cx,|app,cx|{
                if app.request!=generation{return;}
                app.loading=false;
                match result{
                    Ok(Ok(Catalog::List(v)))=>{app.results=v;app.status=format!("{} titles",app.results.len());},
                    Ok(Ok(Catalog::Detail(v)))=>{app.status=format!("{} episodes",v.episodes.len());app.details=Some(v);},
                    Ok(Err(e))=>app.status=format!("Source unavailable: {e:#}"),
                    Err(_)=>app.status="Catalog worker stopped unexpectedly".into(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
    fn navigate(&mut self,page:Page,cx:&mut Context<Self>){self.page=page;cx.notify();}
    fn save_progress(&mut self){
        if let (Some(s),Some(key))=(&self.store,&self.key){if self.pending_resume.is_none() && self.duration>0.0{
            if let Err(e)=s.save_position(key,self.position,self.duration){self.status=format!("Could not save progress: {e}");}
        }}
        self.last_saved=Instant::now();
    }
    fn handle_event(&mut self,event:MpvEvent,cx:&mut Context<Self>){
        match event{
            MpvEvent::Frame=>{
                if let Some(f)=self.engine.as_ref().and_then(|m|m.take_frame()){
                    if let Some(buf)=image::RgbaImage::from_raw(f.width,f.height,f.data){
                        let img=Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buf)]));
                        if let Some(old)=self.old_frame.take(){cx.drop_image(old,None);}
                        self.old_frame=self.frame.replace(img);
                    }
                }
            }
            MpvEvent::FileLoaded=>{
                self.status="Playing".into();
                if let Some(start)=self.pending_resume.take(){if start>1.0{if let Some(m)=&self.engine{let _=m.command(&["seek",&start.to_string(),"absolute"]);}}}
            }
            MpvEvent::EndFile{eof,error}=>{
                if eof{self.position=self.duration;self.save_progress();}
                if let Some(error)=error{self.status=format!("Playback error: {error}");}
                else if eof{self.status="Playback completed".into();}
            }
            MpvEvent::Prop("time-pos",PropValue::Double(v))=>{self.position=v.max(0.);if self.last_saved.elapsed()>=Duration::from_secs(5){self.save_progress();}},
            MpvEvent::Prop("duration",PropValue::Double(v))=>self.duration=v.max(0.),
            MpvEvent::Prop("pause",PropValue::Flag(v))=>{self.paused=v;if v{self.save_progress();}},
            MpvEvent::Prop("speed",PropValue::Double(v))=>self.speed=v,
            _=>{}
        }
    }
    fn ensure_engine(&mut self,cx:&mut Context<Self>)->Result<Arc<Mpv>>{
        if let Some(m)=&self.engine{return Ok(m.clone());}
        let (tx,rx)=futures::channel::mpsc::unbounded();
        let m=Mpv::new(&[("vo","libmpv"),("hwdec","auto-copy"),("idle","yes"),("keep-open","yes"),("ytdl","no"),("config","no"),("terminal","no"),("osc","no"),("sub-auto","no"),("network-timeout","20"),("demuxer-max-bytes","48MiB")],move |ev|{let _=tx.unbounded_send(ev);})?;
        m.set_render_size(960,540);
        self.engine=Some(m.clone());
        cx.spawn(async move |this,cx|{
            use futures::StreamExt;
            let mut rx=rx;
            while let Some(ev)=rx.next().await{
                let mut batch=vec![ev];
                while let Ok(ev)=rx.try_recv(){batch.push(ev);if batch.len()>=128{break;}}
                if this.update(cx,|app,cx|{for ev in batch{app.handle_event(ev,cx);}cx.notify();}).is_err(){break;}
            }
        }).detach();
        Ok(m)
    }
    fn start_media(&mut self,input:String,cx:&mut Context<Self>)->Result<()>{
        let input=validate_media(&input)?;
        let m=self.ensure_engine(cx)?;
        self.save_progress();
        // Stop the previous file before replacing its per-media resume key.
        let _=m.command_sync(&["stop"]);
        let key=match (&self.details,&self.selected_episode){(Some(d),Some(ep))=>format!("{}:episode:{ep}",d.anime.slug),_=>input.clone()};
        let resume=self.store.as_ref().and_then(|s|s.position(&key).ok()).unwrap_or(0.);
        self.key=Some(key);self.position=0.;self.duration=0.;self.pending_resume=Some(resume);
        self.media_title=match (&self.details,&self.selected_episode){(Some(d),Some(ep))=>format!("{} · Episode {ep}",d.anime.title),_=>"Media playback".into()};
        if let Some(old)=self.frame.take(){cx.drop_image(old,None);}
        if let Some(old)=self.old_frame.take(){cx.drop_image(old,None);}
        m.command(&["loadfile",&input,"replace"])?;
        m.set_flag("pause",false);
        self.page=Page::Player;self.status="Opening media…".into();cx.notify();Ok(())
    }
    fn command(&mut self,args:&[&str]){if let Some(m)=&self.engine{if let Err(e)=m.command(args){self.status=e.to_string();}}}
    fn card(&self,a:&Anime,cx:&mut Context<Self>)->impl IntoElement{
        let slug=a.slug.clone();
        div().w(px(164.)).flex().flex_col().gap_2().p_2().bg(rgb(0x211e31)).rounded_lg()
            .child(div().h(px(210.)).w_full().bg(rgb(0x342c4d)).rounded_lg().overflow_hidden().when_some(a.cover.clone(),|d,u|d.child(img(SharedString::from(u)).size_full().object_fit(ObjectFit::Cover))))
            .child(div().text_sm().line_clamp(2).child(a.title.clone()))
            .child(Button::new(SharedString::from(format!("details-{}",a.slug))).label("View anime").on_click(cx.listener(move|this,_,_,cx|this.fetch(None,Some(slug.clone()),cx))))
    }
    fn library_card(&self,e:&Entry,cx:&mut Context<Self>)->impl IntoElement{
        let id=e.id;let link=e.url.clone();
        div().p_4().flex().flex_col().gap_2().bg(rgb(0x211e31)).rounded_lg().child(div().text_lg().child(e.title.clone()))
        .child(div().text_sm().text_color(rgb(0xb9b4ca)).child(format!("{} episodes marked watched",e.watched)))
        .child(div().flex().flex_wrap().gap_2()
            .child(Button::new(SharedString::from(format!("open-{id}"))).label("View anime").on_click(cx.listener(move|this,_,_,cx|match provider::slug_from_link(&link){Ok(s)=>{this.db(|db|db.opened(id),"Opened anime details");this.fetch(None,Some(s),cx);},Err(e)=>{this.status=e.to_string();cx.notify();}})))
            .child(Button::new(SharedString::from(format!("fav-{id}"))).label(if e.favorite{"Unfavorite"}else{"Favorite"}).on_click(cx.listener(move|this,_,_,cx|{this.db(|s|s.favorite(id),"Favorite updated");cx.notify();})))
            .child(Button::new(SharedString::from(format!("plus-{id}"))).label("+ episode").on_click(cx.listener(move|this,_,_,cx|{this.db(|s|s.progress(id,1),"Progress updated");cx.notify();})))
            .child(Button::new(SharedString::from(format!("remove-{id}"))).label("Remove").on_click(cx.listener(move|this,_,_,cx|{this.db(|s|s.remove(id),"Removed");cx.notify();}))))
    }
    fn player_panel(&self,cx:&mut Context<Self>)->impl IntoElement{
        let position=self.position;let duration=self.duration;
        div().flex().flex_col().gap_3()
            .child(div().h(px(if self.full{620.}else{430.})).w_full().bg(rgb(0x050507)).rounded_lg().overflow_hidden()
                .when_some(self.frame.clone(),|d,f|d.child(img(f).size_full().object_fit(ObjectFit::Contain))))
            .child(div().text_lg().child(self.media_title.clone()))
            .child(div().w_full().h(px(5.)).rounded_lg().bg(rgb(0x40384c)).child(div().h_full().w(relative(if duration>0.{(position/duration).clamp(0.,1.) as f32}else{0.})).bg(rgb(0xa78bfa)).rounded_lg()))
            .child(div().text_sm().text_color(rgb(0xc4b8e5)).child(format!("{} / {}   ·   {:.2}×",clock(position),clock(duration),self.speed)))
            .child(div().flex().flex_wrap().gap_2()
                .child(Button::new("pause").label(if self.paused{"Play"}else{"Pause"}).on_click(cx.listener(|this,_,_,cx|{this.command(&["cycle","pause"]);cx.notify();})))
                .child(Button::new("rewind").label("−10s").on_click(cx.listener(|this,_,_,_|this.command(&["seek","-10","relative"]))))
                .child(Button::new("forward").label("+10s").on_click(cx.listener(|this,_,_,_|this.command(&["seek","10","relative"]))))
                .child(Button::new("slower").label("Speed −").on_click(cx.listener(|this,_,_,_|{if let Some(m)=&this.engine{m.set_f64("speed",(this.speed-0.25).max(0.25));}})))
                .child(Button::new("faster").label("Speed +").on_click(cx.listener(|this,_,_,_|{if let Some(m)=&this.engine{m.set_f64("speed",(this.speed+0.25).min(3.0));}})))
                .child(Button::new("subs").label(if self.subtitles{"Subtitles on"}else{"Subtitles off"}).on_click(cx.listener(|this,_,_,cx|{this.subtitles=!this.subtitles;if let Some(m)=&this.engine{m.set_flag("sub-visibility",this.subtitles);}cx.notify();})))
                .child(Button::new("sub-track").label("Next subtitle").on_click(cx.listener(|this,_,_,_|this.command(&["cycle","sid"]))))
                .child(Button::new("fullscreen").label(if self.full{"Exit fullscreen"}else{"Fullscreen"}).on_click(cx.listener(|this,_,window,cx|{window.toggle_fullscreen();this.full=!this.full;cx.notify();}))))
            .child(div().text_sm().text_color(rgb(0xb9b4ca)).child("Quality depends on the supplied media; adaptive source selection is not yet implemented."))
    }
}
fn clock(v:f64)->String{let v=v.max(0.) as u64;format!("{}:{:02}",v/60,v%60)}
fn validate_media(raw:&str)->Result<String>{
    let s=raw.trim().trim_matches('"');
    if let Ok(u)=url::Url::parse(s){
        if u.scheme()=="https"{
            ensure!(u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none(),"Invalid HTTPS media URL");
            let p=u.path().to_ascii_lowercase();
            ensure!([".mp4",".mkv",".webm",".m3u8",".mov"].iter().any(|ext|p.ends_with(ext)),"Provide a direct authorized media file or playlist, not a website");
            return Ok(u.to_string());
        }
    }
    let p=std::path::Path::new(s).canonicalize().context("Choose an existing local video or authorized HTTPS media URL")?;
    ensure!(p.is_file(),"Not a local media file");
    ensure!(["mp4","mkv","webm","mov","avi","m4v","ts"].contains(&p.extension().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase().as_str()),"Unsupported local video extension");
    Ok(p.to_string_lossy().into_owned())
}
impl Render for AniZen {
    fn render(&mut self,_:&mut Window,cx:&mut Context<Self>)->impl IntoElement{
        let mut nav=div().w(px(190.)).flex_shrink_0().flex().flex_col().gap_3().p_4().bg(rgb(0x14121f))
            .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(rgb(0xb69bff)).child("AniZen"))
            .child(div().text_xs().text_color(rgb(0xaca4bf)).child("YOUR ANIME. YOUR WAY."));
        for p in [Page::Discover,Page::Watchlist,Page::Favorites,Page::History,Page::Player,Page::Settings]{
            nav=nav.child(Button::new(p.label()).label(if self.page==p{format!("• {}",p.label())}else{p.label().into()}).on_click(cx.listener(move|this,_,_,cx|{this.navigate(p,cx);})));
        }
        let mut body=div().flex().flex_col().gap_4().p_5().child(div().text_2xl().font_weight(FontWeight::BOLD).child(self.page.label()));
        match self.page{
            Page::Discover=>{
                body=body.child(div().flex().items_center().gap_2().child(div().flex_1().child(Input::new(&self.search)))
                    .child(Button::new("search").label("Search").on_click(cx.listener(|this,_,_,cx|{let q=this.search.read(cx).value().to_string();this.fetch(Some(q),None,cx);})))
                    .child(Button::new("trending").label("Trending").on_click(cx.listener(|this,_,_,cx|this.fetch(None,None,cx)))));
                if self.loading{body=body.child("Loading titles…");}
                else if self.results.is_empty(){body=body.child("No titles available. Use Search or retry Trending.");}
                let mut grid=div().flex().flex_wrap().gap_4();
                for a in &self.results{grid=grid.child(self.card(a,cx));}
                body=body.child(grid);
            }
            Page::Details=>{
                body=body.child(Button::new("back").label("Back to discovery").on_click(cx.listener(|this,_,_,cx|this.navigate(Page::Discover,cx))));
                if self.loading{body=body.child("Loading details and episodes…");}
                if let Some(d)=&self.details{
                    let title=d.anime.title.clone();let url=provider::link(&d.anime.slug);
                    body=body.child(div().flex().gap_4().child(div().w(px(170.)).h(px(240.)).bg(rgb(0x342c4d)).when_some(d.anime.cover.clone(),|e,u|e.child(img(SharedString::from(u)).size_full().object_fit(ObjectFit::Cover))))
                        .child(div().flex_1().flex().flex_col().gap_3().child(div().text_2xl().child(title.clone())).child(div().text_sm().child(d.anime.description.clone())).child(Button::new("save-title").label("Save to watchlist").on_click(cx.listener(move|this,_,_,cx|{this.db(|s|s.add(&title,&url),"Saved to watchlist");cx.notify();})))));
                    body=body.child(div().text_lg().child("Episodes"));
                    let mut ep=div().flex().flex_wrap().gap_2();
                    for e in &d.episodes{
                        let number=e.number.clone();let label=if e.title.is_empty(){format!("Ep {}",number)}else{format!("Ep {} · {}",number,e.title)};
                        ep=ep.child(Button::new(SharedString::from(format!("ep-{}",number))).label(label).on_click(cx.listener(move|this,_,_,cx|{this.selected_episode=Some(number.clone());this.page=Page::Player;this.status="Episode selected. A permitted direct media source is required; ReAnime playback resolution is not available.".into();cx.notify();})));
                    }
                    body=body.child(ep);
                }
            }
            Page::Watchlist|Page::Favorites|Page::History=>{
                let mut entries:Vec<_>=self.entries.iter().filter(|e|match self.page{Page::Favorites=>e.favorite,Page::History=>e.last_opened.is_some(),_=>true}).collect();
                if self.page==Page::History{entries.sort_by_key(|e|std::cmp::Reverse(e.last_opened));}
                if entries.is_empty(){body=body.child("Nothing here yet. Save titles from Discover.");}
                for e in entries{body=body.child(self.library_card(e,cx));}
            }
            Page::Player=>{
                if !self.full{
                    body=body.child(div().flex().gap_2().child(div().flex_1().child(Input::new(&self.media)))
                        .child(Button::new("load-media").label("Play media").on_click(cx.listener(|this,_,_,cx|{let input=this.media.read(cx).value().to_string();if let Err(e)=this.start_media(input,cx){this.status=e.to_string();cx.notify();}}))));
                    if let Some(ep)=&self.selected_episode{body=body.child(format!("Selected episode: {ep} · direct source required"));}
                }
                body=body.child(self.player_panel(cx));
            }
            Page::Settings=>{
                body=body.child("AniZen 0.2 · Native client preview")
                    .child("ReAnime metadata routes are experimental. Direct episode stream integration is not verified.")
                    .child("Playback uses embedded libmpv with hardware decoding requested. A compatible libmpv runtime is required.")
                    .child("Saved titles and playback positions remain local. No external browser is launched.")
                    .child(Button::new("clear-history").label("Clear title opening history").on_click(cx.listener(|this,_,_,cx|{this.db(|s|s.clear_history(),"History cleared");cx.notify();})));
            }
        }
        div().size_full().flex().bg(rgb(0x100f19)).text_color(rgb(0xf5f3fa))
            .when(!self.full,|d|d.child(nav))
            .child(div().flex_1().min_w_0().flex().flex_col()
            .child(div().id("content").flex_1().min_h_0().overflow_y_scroll().child(body))
            .child(div().p_3().bg(rgb(0x1a1727)).text_sm().text_color(rgb(0xb9a8e8)).child(self.status.clone())))
    }
}
fn main(){
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx|{
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions{window_bounds:Some(WindowBounds::Windowed(Bounds::centered(None,size(px(1250.),px(850.)),cx))),..Default::default()},cx,|window,cx|cx.new(|cx|AniZen::new(window,cx))).expect("Could not open AniZen");
        cx.activate(true);
    });
}
