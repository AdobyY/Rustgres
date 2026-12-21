//! Needs `npm run build` in `web/` first.

mod common;

use common::app::App;

#[tokio::test]
async fn interface_is_served_with_compression_and_caching() {
    let app = App::new();
    let page = app.get("/").await.ok();
    let html = String::from_utf8(page.body.clone()).unwrap();
    assert!(html.contains("<title>Rustgres</title>"));
    assert_eq!(page.header("cache-control").as_deref(), Some("no-cache"));
    assert_eq!(page.header("content-encoding"), None);
    assert_eq!(app.get("/some/page").await.ok().body, page.body);

    let script = html.split('"').find(|part| part.ends_with(".js")).unwrap();
    let br = app.send("GET", script, None, &[("accept-encoding", "gzip, br;q=1.0")]).await.ok();
    assert_eq!(br.header("content-encoding").as_deref(), Some("br"));
    assert_eq!(br.header("content-type").as_deref(), Some("text/javascript; charset=utf-8"));
    assert!(br.header("cache-control").unwrap().contains("immutable"));
    assert!(br.body.len() < app.get(script).await.body.len() / 2);

    assert_eq!(app.get("/assets/missing.js").await.status, 404);
    assert_eq!(app.get("/../Cargo.toml").await.ok().body, page.body);
}
