use anyhow::{bail, Context, Result};
use droplink::{discovery, net, protocol::Offer, transfer};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncBufReadExt, BufReader, Lines, Stdin};

async fn approve(
    lines: &mut Lines<BufReader<Stdin>>,
    offer: Offer,
    sender: String,
    addr: std::net::SocketAddr,
) -> bool {
    let token = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
    println!(
        "From {addr} · sender {sender}\nAccept {:?} ({} bytes)? Type: accept {token}",
        offer.name, offer.size
    );
    let _ = std::io::stdout().flush();
    matches!(lines.next_line().await,Ok(Some(line)) if line.trim()==format!("accept {token}"))
}
#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref(){
 Some("send")=>{
    let ticket=args.next().context("Missing receiver connection code")?;
    let path=args.next().context("Missing file or folder")?;
    let identity=net::Identity::generate()?;
    println!("Sender fingerprint: {}",identity.sender_id()?);
    transfer::send_as(&identity,&ticket,Path::new(&path),&|_,_|{}).await?;
    println!("Delivery verified");
 }
 Some("discover")=>{
    let daemon=mdns_sd::ServiceDaemon::new()?;
    discovery::browse(&daemon,"",|_,peer|if let Some(p)=peer{println!("{} ({}) · {}\n{}",p.name,p.platform,p.fingerprint,p.ticket)}).await?;
 }
 Some("receive")=>{
    let dir=PathBuf::from(args.next().context("Missing download directory")?);
    let identity=net::Identity::generate()?;
    let endpoint=identity.listen("0.0.0.0:0".parse()?)?;
    let port=endpoint.local_addr()?.port();
    if let Err(e)=droplink::manual::advertise(&identity,port).await{eprintln!("Manual address discovery unavailable: {e}")}
    let _discovery=discovery::announce(&identity,"DropLink CLI",port).inspect_err(|e|eprintln!("Multicast discovery unavailable: {e}")).ok();
    println!("Compare this fingerprint on the sender: {}\n{}",net::fingerprint(&identity.cert),identity.ticket(discovery::local_addr(port)?));
    let receiver=transfer::Receiver::default();
    let mut lines=BufReader::new(tokio::io::stdin()).lines();
    while let Some(incoming)=endpoint.accept().await{
        let Ok(conn)=incoming.await else{continue};let addr=conn.remote_address();
        match receiver.receive(conn,&dir,|offer,sender|approve(&mut lines,offer,sender,addr),&|_,_|{}).await{
            Ok(path)=>println!("Saved {}",path.display()),Err(e)=>eprintln!("Transfer ended: {e}"),
        }
    }
 }
 _=>bail!("Usage: droplink discover | droplink receive DIRECTORY | droplink send CONNECTION_CODE FILE_OR_FOLDER")
 };
    Ok(())
}
