use droplink::{
    net::{self, Identity},
    protocol::*,
    transfer::{send, Receiver},
};
use tempfile::tempdir;
#[tokio::test]
async fn rejects_wrong_receiver_certificate() {
    let id = Identity::generate().unwrap();
    let other = Identity::generate().unwrap();
    let ep = id.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = other.ticket(ep.local_addr().unwrap());
    let server = async { assert!(ep.accept().await.unwrap().await.is_err()) };
    let client = async { assert!(net::connect(&ticket).await.is_err()) };
    tokio::join!(server, client);
}
#[tokio::test]
async fn rejects_denied_offer_without_writing() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let path = src.path().join("private.txt");
    std::fs::write(&path, b"a").unwrap();
    let id = Identity::generate().unwrap();
    let ep = id.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = id.ticket(ep.local_addr().unwrap());
    let server = async {
        let conn = ep.accept().await.unwrap().await.unwrap();
        assert!(Receiver::default()
            .receive(conn, dst.path(), |_, _| async { false }, &|_, _| {})
            .await
            .is_err())
    };
    let client = async { assert!(send(&ticket, &path, &|_, _| {}).await.is_err()) };
    tokio::join!(server, client);
    assert_eq!(std::fs::read_dir(dst).unwrap().count(), 0);
}
#[tokio::test]
async fn bad_digest_never_publishes() {
    let dst = tempdir().unwrap();
    let id = Identity::generate().unwrap();
    let ep = id.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = id.ticket(ep.local_addr().unwrap());
    let server = async {
        let conn = ep.accept().await.unwrap().await.unwrap();
        let err = Receiver::default()
            .receive(conn, dst.path(), |_, _| async { true }, &|_, _| {})
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Integrity"))
    };
    let client = async {
        let (_ep, c) = net::connect(&ticket).await.unwrap();
        let (mut out, mut input) = c.open_bi().await.unwrap();
        write_frame(&mut out, &id.prove(&c).unwrap()).await.unwrap();
        write_frame(
            &mut out,
            &Offer {
                version: 1,
                name: "file".into(),
                size: 1,
                hash: "0".repeat(64),
            },
        )
        .await
        .unwrap();
        let _: Reply = read_frame(&mut input).await.unwrap();
        write_frame(&mut out, &0u64).await.unwrap();
        out.write_all(b"x").await.unwrap();
        out.finish().unwrap();
        let _ = input.read_to_end(128).await;
    };
    tokio::join!(server, client);
    assert!(!dst.path().join("file").exists());
}
#[tokio::test]
async fn oversized_frame_is_rejected_before_body() {
    assert!(read_frame::<Offer>(&mut [255u8; 4].as_slice())
        .await
        .unwrap_err()
        .to_string()
        .contains("too large"))
}
#[test]
fn archive_has_relative_files() {
    let src = tempdir().unwrap();
    let d = src.path().join("folder");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("sub/example"), b"hello").unwrap();
    let (_temp, p) = droplink::folder::pack(&d).unwrap();
    let mut a = tar::Archive::new(std::fs::File::open(p).unwrap());
    assert!(a.entries().unwrap().any(|e| e
        .unwrap()
        .path()
        .unwrap()
        .ends_with("folder/sub/example")))
}

#[tokio::test]
async fn replayed_sender_proof_fails_on_a_new_connection() {
    let server = Identity::generate().unwrap();
    let sender = Identity::generate().unwrap();
    let ep = server.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = server.ticket(ep.local_addr().unwrap());
    let join = async {
        let (a, b) = tokio::join!(
            async { ep.accept().await.unwrap().await.unwrap() },
            net::connect(&ticket)
        );
        (a, b.unwrap())
    };
    let (a, (_endpoint, b)) = join.await;
    let proof = sender.prove(&b).unwrap();
    assert_eq!(proof.verify(&a).unwrap(), sender.sender_id().unwrap());
    let (second, _client) = tokio::join!(
        async { ep.accept().await.unwrap().await.unwrap() },
        net::connect(&ticket)
    );
    assert!(proof.verify(&second).is_err());
}
#[tokio::test]
async fn retry_recognizes_verified_file_without_overwriting() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let path = src.path().join("report");
    std::fs::write(&path, b"abc").unwrap();
    let id = Identity::generate().unwrap();
    let ep = id.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let ticket = id.ticket(ep.local_addr().unwrap());
    for expected in [true, true, false] {
        if !expected {
            std::fs::write(&path, b"xyz").unwrap()
        }
        let server = async {
            Receiver::default()
                .receive(
                    ep.accept().await.unwrap().await.unwrap(),
                    dst.path(),
                    |_, _| async { true },
                    &|_, _| {},
                )
                .await
        };
        let (sent, received) = tokio::join!(send(&ticket, &path, &|_, _| {}), server);
        assert_eq!(sent.is_ok(), expected, "{sent:?}");
        assert_eq!(received.is_ok(), expected);
        assert_eq!(std::fs::read(dst.path().join("report")).unwrap(), b"abc");
    }
}
