use droplink::{
    net::Identity,
    protocol::*,
    transfer::{send, Receiver},
};
use std::sync::Mutex;
use tempfile::tempdir;
#[tokio::test]
async fn interrupted_then_resumed_over_quic() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let bytes = vec![0x42; 2 * BLOCK + 73];
    let path = src.path().join("sample.bin");
    std::fs::write(&path, &bytes).unwrap();
    let identity = Identity::generate().unwrap();
    let ep = identity.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = identity.ticket(ep.local_addr().unwrap());
    let dir = dst.path().to_owned();
    let server = tokio::spawn(async move {
        let r = Receiver::default();
        for i in 0..2 {
            let conn = ep.accept().await.unwrap().await.unwrap();
            let result = r
                .receive(conn, &dir, |_, _| async { true }, &|_, _| {})
                .await;
            assert_eq!(result.is_ok(), i == 1, "{result:?}");
        }
    });
    let (_ep, conn) = droplink::net::connect(&ticket).await.unwrap();
    let (mut out, mut input) = conn.open_bi().await.unwrap();
    let offer = Offer {
        version: VERSION,
        name: "sample.bin".into(),
        hash: blake3::hash(&bytes).to_hex().to_string(),
        size: bytes.len() as u64,
    };
    write_frame(&mut out, &identity.prove(&conn).unwrap())
        .await
        .unwrap();
    write_frame(&mut out, &offer).await.unwrap();
    let _: Reply = read_frame(&mut input).await.unwrap();
    write_frame(&mut out, &0u64).await.unwrap();
    out.write_all(&bytes[..BLOCK]).await.unwrap();
    out.finish().unwrap();
    let _ = out.stopped().await;
    let offsets = Mutex::new(vec![]);
    send(&ticket, &path, &|n, _| offsets.lock().unwrap().push(n))
        .await
        .unwrap();
    server.await.unwrap();
    assert_eq!(offsets.lock().unwrap()[0], BLOCK as u64);
    assert_eq!(std::fs::read(dst.path().join("sample.bin")).unwrap(), bytes);
}
#[test]
fn unsafe_names() {
    for name in [
        "../x",
        "/etc/passwd",
        "back\\slash",
        "COM1.exe",
        "a:evil",
        "..",
        "a.",
        "conin$",
    ] {
        assert!(Offer {
            version: 1,
            name: name.into(),
            size: 0,
            hash: "0".repeat(64)
        }
        .validate()
        .is_err());
    }
}
#[test]
fn version_one_fixture() {
    let o:Offer=serde_json::from_str(r#"{"version":1,"name":"photo.jpg","size":8589934592,"hash":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#).unwrap();
    o.validate().unwrap();
    assert_eq!(o.size, 1 << 33);
}
