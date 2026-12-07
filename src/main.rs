#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
mod player;
mod store;

use gpui_kit::*;
use gpui_kit::component::{button::Button, input::{Input, InputState}};
use store::{Entry, Store, HOME};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Home, Library, Favorites, History, Local, Settings }
impl Page {
    fn label(self) -> &'static str { match self {
        Self::Home=>"Discover", Self::Library=>"Watchlist", Self::Favorites=>"Favorites",
        Self::History=>"History", Self::Local=>"Local player", Self::Settings=>"Settings",
    }}
}

struct AniZen {
    page: Page,
    store: Option<Store>,
    entries: Vec<Entry>,
    title: Entity<InputState>,
    link: Entity<InputState>,
    filter: Entity<InputState>,
    file: Entity<InputState>,
    status: String,
}
impl AniZen {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (store,status)=match Store::local() {
            Ok(s)=>(Some(s),String::new()), Err(e)=>(None,format!("Database unavailable: {e}")),
        };
        let mut app=Self { page:Page::Home,store,entries:vec![],status,
            title:cx.new(|cx|InputState::new(window,cx).placeholder("Anime title")),
            link:cx.new(|cx|InputState::new(window,cx).placeholder("https://reanime.cz/…")),
            filter:cx.new(|cx|InputState::new(window,cx).placeholder("Filter saved anime")),
            file:cx.new(|cx|InputState::new(window,cx).placeholder("Full path to local video file")),
        };
        app.reload(); app
    }
    fn reload(&mut self) {
        if let Some(s)=&self.store { match s.entries() { Ok(rows)=>self.entries=rows,Err(e)=>self.status=format!("Could not read library: {e}") } }
    }
    fn action(&mut self, f: impl FnOnce(&Store)->anyhow::Result<()>, message:&str) {
        self.status=match &self.store { Some(s)=>match f(s) {Ok(())=>message.into(),Err(e)=>e.to_string()},None=>"Database unavailable; restart after checking data folder permissions.".into() };
        self.reload();
    }
    fn open_link(&mut self, url:&str, id:Option<i64>) {
        let result=store::reanime_url(url).and_then(|url|open::that(url).map_err(Into::into));
        match result {
            Ok(())=> { if let Some(id)=id { self.action(|s|s.opened(id),"Opened in your browser"); } else {self.status="Opened ReAnime in your browser".into();} },
            Err(e)=>self.status=e.to_string(),
        }
    }
    fn card(&self,e:&Entry,cx:&mut Context<Self>)->impl IntoElement {
        let id=e.id; let link=e.url.clone();
        div().flex().flex_col().gap_2().p_4().rounded_lg().bg(rgb(0x1c1b2c))
            .child(div().text_lg().child(e.title.clone()))
            .child(div().text_sm().text_color(rgb(0xa9a4bd)).child(format!("{} episodes marked watched",e.watched)))
            .child(div().flex().flex_wrap().gap_2()
                .child(Button::new(SharedString::from(format!("open-{id}"))).label("Open on ReAnime").on_click(cx.listener(move |this,_,_,cx|{this.open_link(&link,Some(id));cx.notify();})))
                .child(Button::new(SharedString::from(format!("fav-{id}"))).label(if e.favorite {"Unfavorite"} else {"Favorite"}).on_click(cx.listener(move |this,_,_,cx|{this.action(|s|s.favorite(id),"Favorite updated");cx.notify();})))
                .child(Button::new(SharedString::from(format!("minus-{id}"))).label("− Episode").on_click(cx.listener(move |this,_,_,cx|{this.action(|s|s.progress(id,-1),"Progress updated");cx.notify();})))
                .child(Button::new(SharedString::from(format!("plus-{id}"))).label("+ Episode").on_click(cx.listener(move |this,_,_,cx|{this.action(|s|s.progress(id,1),"Progress updated");cx.notify();})))
                .child(Button::new(SharedString::from(format!("remove-{id}"))).label("Remove").on_click(cx.listener(move |this,_,_,cx|{this.action(|s|s.remove(id),"Entry removed");cx.notify();}))))
    }
}
impl Render for AniZen {
    fn render(&mut self,_:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let mut nav=div().w(px(205.)).flex_shrink_0().flex().flex_col().gap_2().p_4().bg(rgb(0x13121e))
            .child(div().text_2xl().text_color(rgb(0xb8a0ff)).child("AniZen"))
            .child(div().text_sm().text_color(rgb(0xa9a4bd)).child("YOUR ANIME. YOUR WAY."));
        for page in [Page::Home,Page::Library,Page::Favorites,Page::History,Page::Local,Page::Settings] {
            let label=if self.page==page {format!("▸  {}",page.label())} else {page.label().into()};
            nav=nav.child(Button::new(page.label()).label(label).on_click(cx.listener(move |this,_,_,cx|{this.page=page;cx.notify();})));
        }
        let mut body=div().flex().flex_col().gap_4().p_6().child(div().text_2xl().child(self.page.label()));
        match self.page {
            Page::Home=> {
                body=body.child(div().bg(rgb(0x292140)).rounded_lg().p_6().flex().flex_col().gap_3()
                    .child(div().text_2xl().child("Discover your next anime"))
                    .child(div().text_color(rgb(0xc4b8e5)).child("ReAnime is the web content source. Browse its catalog, schedules, search and episode pages in your browser."))
                    .child(Button::new("browse").label("Open ReAnime").on_click(cx.listener(|this,_,_,cx|{this.open_link(HOME,None);cx.notify();}))))
                    .child(div().text_lg().child("Your library"))
                    .child(div().text_color(rgb(0xa9a4bd)).child(format!("{} saved titles  ·  {} favorites",self.entries.len(),self.entries.iter().filter(|e|e.favorite).count())));
                for e in self.entries.iter().take(3) { body=body.child(self.card(e,cx)); }
            }
            Page::Library|Page::Favorites|Page::History=>{
                if self.page==Page::Library {
                    body=body.child(div().flex().flex_col().gap_2().p_4().rounded_lg().bg(rgb(0x1c1b2c))
                        .child("Save a ReAnime title").child(Input::new(&self.title)).child(Input::new(&self.link))
                        .child(Button::new("save").label("Add to watchlist").on_click(cx.listener(|this,_,_,cx|{
                            let title=this.title.read(cx).value().to_string(); let link=this.link.read(cx).value().to_string();
                            this.action(|s|s.add(&title,&link),"Saved to watchlist");cx.notify();
                        }))));
                }
                body=body.child(div().flex().gap_2().items_center().child(div().flex_1().child(Input::new(&self.filter)))
                    .child(Button::new("filter").label("Apply filter").on_click(cx.listener(|_,_,_,cx|cx.notify()))));
                let query=self.filter.read(cx).value().to_lowercase();
                let mut rows:Vec<_>=self.entries.iter().filter(|e|e.title.to_lowercase().contains(&query)&&match self.page {Page::Favorites=>e.favorite,Page::History=>e.last_opened.is_some(),_=>true}).collect();
                if self.page==Page::History {rows.sort_by_key(|e|std::cmp::Reverse(e.last_opened));}
                if rows.is_empty() {body=body.child(div().text_color(rgb(0xa9a4bd)).child("No matching saved titles."));}
                for e in rows {body=body.child(self.card(e,cx));}
            }
            Page::Local=>{
                body=body.child(div().text_color(rgb(0xa9a4bd)).child("Play a local media file using mpv. Install mpv and add it to PATH first. Playback opens in a separate native player."))
                    .child(Input::new(&self.file)).child(Button::new("play-local").label("Play local video").on_click(cx.listener(|this,_,_,cx|{
                        let path=this.file.read(cx).value().to_string();
                        this.status=match player::play_local(&path){Ok(())=>"Started mpv".into(),Err(e)=>e.to_string()};cx.notify();
                    })));
            }
            Page::Settings=>{
                body=body.child("AniZen 0.1.0 · Native desktop foundation")
                    .child("Content source: https://reanime.cz/")
                    .child("Your watchlist and manual progress are stored locally in SQLite. No AniZen account or telemetry.")
                    .child("Opening ReAnime uses your browser and its normal privacy/security settings.")
                    .child(Button::new("clear-history").label("Clear local opening history").on_click(cx.listener(|this,_,_,cx|{this.action(|s|s.clear_history(),"Opening history cleared");cx.notify();})))
                    .child("Direct catalog and native streaming integration are not available in this build.");
            }
        }
        div().size_full().flex().bg(rgb(0x101019)).text_color(rgb(0xf4f4f8)).child(nav)
            .child(div().flex_1().min_w_0().flex().flex_col()
                .child(div().id("content").flex_1().min_h_0().overflow_y_scroll().child(body))
                .child(div().p_3().bg(rgb(0x171623)).text_sm().text_color(rgb(0xc4b8e5)).child(if self.status.is_empty(){"ReAnime • Local-first desktop companion".into()}else{self.status.clone()})))
    }
}
fn main() {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions { window_bounds:Some(WindowBounds::Windowed(Bounds::centered(None,size(px(1100.),px(760.)),cx))), ..Default::default() },cx,|window,cx|cx.new(|cx|AniZen::new(window,cx))).expect("Could not open AniZen window");
        cx.activate(true);
    });
}
