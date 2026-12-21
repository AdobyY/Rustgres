mod common;

#[tokio::test]
async fn healthz_needs_no_login() {
    let r = common::app::App::new().get("/healthz").await.ok();
    assert_eq!(r.body, b"ok");
}
