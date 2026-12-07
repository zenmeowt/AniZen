//! Bounded, HTTPS-only artwork client for GPUI's remote image elements.
use gpui_kit::http_client;
use std::{io::Read, sync::Arc, time::Duration};

pub struct ArtworkClient { ua: http_client::http::HeaderValue }
impl ArtworkClient {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { ua: http_client::http::HeaderValue::from_static("AniZen/0.2 (desktop artwork client)") })
    }
}
impl http_client::HttpClient for ArtworkClient {
    fn user_agent(&self) -> Option<&http_client::http::HeaderValue> { Some(&self.ua) }
    fn proxy(&self) -> Option<&http_client::Url> { None }
    fn send(&self, req: http_client::Request<http_client::AsyncBody>)
        -> futures::future::BoxFuture<'static, anyhow::Result<http_client::Response<http_client::AsyncBody>>> {
        let uri=req.uri().to_string();
        let (tx,rx)=futures::channel::oneshot::channel();
        // GPUI may issue several artwork requests concurrently. Bound network waits and body size.
        std::thread::spawn(move||{
            let result=(|| -> anyhow::Result<Vec<u8>> {
                let url=url::Url::parse(&uri)?;
                anyhow::ensure!(crate::provider::allowed_artwork(&url),"Artwork URL not permitted");
                let agent:ureq::Agent=ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).max_redirects(0).build().into();
                let mut response=agent.get(url.as_str()).call()?;
                anyhow::ensure!(response.status().is_success(),"Artwork request failed");
                let mut bytes=Vec::new();
                response.body_mut().with_config().limit(8*1024*1024).reader().read_to_end(&mut bytes)?;
                Ok(bytes)
            })();
            let _=tx.send(result);
        });
        Box::pin(async move {
            let bytes=rx.await??;
            Ok(http_client::Response::builder().status(200).body(http_client::AsyncBody::from(bytes))?)
        })
    }
}
