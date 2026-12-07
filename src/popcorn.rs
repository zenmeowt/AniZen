//! Windows-only, isolated third-party website panel.
//! No script injection, custom protocol, native IPC handler or stream extraction.
pub const HOME: &str = "https://popcornmovies.st/";

fn allowed_navigation(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
            && u.port().is_none()
            && matches!(u.host_str(), Some("popcornmovies.st" | "www.popcornmovies.st"))
    })
}

#[cfg(windows)]
pub struct Panel {
    view: wry::WebView,
    geometry: (i32, i32, u32, u32),
}
#[cfg(windows)]
impl Panel {
    fn geometry(window: &gpui_kit::Window) -> (i32, i32, u32, u32) {
        // Match the fixed native sidebar, toolbar, and status bar. WebView2
        // child bounds are relative to the parent client area in physical pixels.
        let scale = window.scale_factor();
        let viewport = window.viewport_size();
        let x = (178.0 * scale).round() as i32;
        let y = (64.0 * scale).round() as i32;
        let width = ((f32::from(viewport.width) - 178.0) * scale).round().max(1.0) as u32;
        let height = ((f32::from(viewport.height) - 96.0) * scale).round().max(1.0) as u32;
        (x, y, width, height)
    }
    fn rect((x,y,width,height): (i32,i32,u32,u32)) -> wry::Rect {
        wry::Rect {
            position: wry::dpi::PhysicalPosition::new(x,y).into(),
            size: wry::dpi::PhysicalSize::new(width,height).into(),
        }
    }
    pub fn new(window: &gpui_kit::Window) -> anyhow::Result<Self> {
        let geometry = Self::geometry(window);
        let view = wry::WebViewBuilder::new()
            .with_url(HOME)
            .with_incognito(true)
            .with_devtools(false)
            .with_general_autofill_enabled(false)
            .with_navigation_handler(|uri| allowed_navigation(&uri))
            .with_new_window_req_handler(|_,_| wry::NewWindowResponse::Deny)
            .with_permission_handler(|_| wry::PermissionResponse::Deny)
            .with_download_started_handler(|_,_| false)
            .with_bounds(Self::rect(geometry))
            .build_as_child(window)
            .map_err(|e| anyhow::anyhow!("Could not initialize the Movies & TV panel: {e}. Check that Microsoft Edge WebView2 Runtime is installed."))?;
        Ok(Self {view, geometry})
    }
    pub fn resize(&mut self, window: &gpui_kit::Window) -> anyhow::Result<()> {
        let geometry=Self::geometry(window);
        if self.geometry != geometry {
            self.view.set_bounds(Self::rect(geometry)).map_err(|e| anyhow::anyhow!("Could not resize the web panel: {e}"))?;
            self.geometry=geometry;
        }
        Ok(())
    }
    pub fn home(&self) -> anyhow::Result<()> {
        self.view.load_url(HOME).map_err(|e|anyhow::anyhow!("{e}"))
    }
    pub fn reload(&self) -> anyhow::Result<()> {
        self.view.reload().map_err(|e|anyhow::anyhow!("{e}"))
    }
    pub fn back(&self) -> anyhow::Result<()> {
        if self.view.can_go_back().map_err(|e|anyhow::anyhow!("{e}"))? {
            self.view.go_back().map_err(|e|anyhow::anyhow!("{e}"))?;
        }
        Ok(())
    }
}
#[cfg(not(windows))]
pub struct Panel;
#[cfg(not(windows))]
impl Panel {
    pub fn new(_: &gpui_kit::Window) -> anyhow::Result<Self> { anyhow::bail!("Movies & TV requires Windows WebView2") }
    pub fn resize(&mut self, _: &gpui_kit::Window) -> anyhow::Result<()> { Ok(()) }
    pub fn home(&self) -> anyhow::Result<()> { Ok(()) }
    pub fn reload(&self) -> anyhow::Result<()> { Ok(()) }
    pub fn back(&self) -> anyhow::Result<()> { Ok(()) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricts_top_level_navigation() {
        assert!(allowed_navigation(HOME));
        assert!(allowed_navigation("https://www.popcornmovies.st/movies"));
        for url in ["http://popcornmovies.st/","https://popcornmovies.st.evil.test/","https://user@popcornmovies.st/","https://popcornmovies.st:8443/","file:///C:/secret","javascript:alert(1)","https://example.com/"] {
            assert!(!allowed_navigation(url), "{url}");
        }
    }
}
