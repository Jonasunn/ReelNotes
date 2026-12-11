//! Ping á staðarnetinu (LAN): hver ReelNotes lætur vita af sér á netinu (UDP-útsending á
//! port 47811 á nokkurra sekúndna fresti) og finnur þannig aðra sem eru með ReelNotes opið.
//! Ping fer svo beint á tölvu viðtakandans og hún staðfestir móttöku. Ekkert fer út fyrir
//! staðarnetið og enginn netþjónn er notaður.
//!
//! Pakkarnir eru lítill JSON-texti:
//!   {"app":"ReelNotes","kind":"hello","id":"<eintak>","name":"Jón","port":47811,"reply":false}
//!   {"app":"ReelNotes","kind":"ping", "id":"<eintak>","name":"Anna","port":47811,"ping":{…}}
//!   {"app":"ReelNotes","kind":"ack",  "id":"<eintak>","name":"Jón","port":47811,"ack":"<ping-id>"}
//!   {"app":"ReelNotes","kind":"bye",  "id":"<eintak>","name":"Jón","port":47811}

use crate::ping::Ping;
use crate::review::same_user;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Portið sem allir hlusta á og tilkynna sig á.
pub const PORT: u16 = 47811;
const APP: &str = "ReelNotes";
/// Hversu oft hver tölva lætur vita af sér.
const ANNOUNCE_EVERY: Duration = Duration::from_secs(5);
/// Tölva sem hefur ekki látið heyra í sér svona lengi telst farin.
const FORGET_AFTER: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Packet {
    app: String,
    kind: String,
    id: String,
    name: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    reply: bool,
    #[serde(default)]
    ping: Option<Ping>,
    #[serde(default)]
    ack: Option<String>,
    /// Skipun frá ReelNotes sem var ræst á sömu tölvu (t.d. úr hægrismellsvalmynd Explorer):
    /// „open“ eða „puls“, og slóð myndbandsins.
    #[serde(default)]
    cmd: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Peer {
    pub name: String,
    pub addr: SocketAddr,
    pub seen: Instant,
}

/// Niðurstaða þess að senda ping beint: hverjir fengu það og hverjir ekki.
#[derive(Debug, Clone)]
pub struct Delivery {
    pub delivered: Vec<String>,
    pub offline: Vec<String>,
    /// Auðkenni pinga sem bárust.
    pub delivered_ids: Vec<String>,
    /// Ping sem náðu ekki til viðtakanda (hann er ekki með ReelNotes opið).
    pub undelivered: Vec<Ping>,
}

struct Shared {
    socket: UdpSocket,
    me: String,
    my_port: u16,
    discovery_port: u16,
    name: Mutex<String>,
    peers: Mutex<HashMap<String, Peer>>,
    acks: Mutex<HashSet<String>>,
}

pub struct Lan {
    shared: Arc<Shared>,
    pub incoming: Receiver<Ping>,
    /// Skipanir frá ReelNotes sem var ræst aftur á þessari tölvu: (skipun, slóð).
    pub commands: Receiver<(String, String)>,
    pub deliveries: Receiver<Delivery>,
    delivery_tx: Sender<Delivery>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn packet(&self, kind: &str) -> Packet {
        Packet {
            app: APP.into(),
            kind: kind.into(),
            id: self.me.clone(),
            name: self.name.lock().unwrap().clone(),
            port: self.my_port,
            reply: false,
            ping: None,
            ack: None,
            cmd: None,
            path: None,
        }
    }

    fn send(&self, p: &Packet, to: SocketAddr) {
        if let Ok(b) = serde_json::to_vec(p) {
            let _ = self.socket.send_to(&b, to);
        }
    }

    /// Útsending á öll staðarnet tölvunnar (og á 255.255.255.255).
    fn broadcast(&self, p: &Packet) {
        let mut ports = vec![self.discovery_port];
        if self.my_port != self.discovery_port {
            ports.push(self.my_port);
        }
        for addr in broadcast_addresses() {
            for port in &ports {
                self.send(p, SocketAddr::V4(SocketAddrV4::new(addr, *port)));
            }
        }
    }
}

/// Útsendingarvistföng allra IPv4-neta sem tölvan er á.
pub fn broadcast_addresses() -> Vec<Ipv4Addr> {
    let mut v = vec![Ipv4Addr::BROADCAST];
    if let Ok(ifs) = if_addrs::get_if_addrs() {
        for i in ifs {
            if i.is_loopback() {
                continue;
            }
            if let if_addrs::IfAddr::V4(a) = i.addr {
                let b = a.broadcast.unwrap_or_else(|| {
                    let ip = u32::from(a.ip);
                    let mask = u32::from(a.netmask);
                    Ipv4Addr::from(ip | !mask)
                });
                if !v.contains(&b) {
                    v.push(b);
                }
            }
        }
    }
    v
}

impl Lan {
    /// Byrjar að hlusta á `port` og tilkynna sig á `discovery_port` (venjulega bæði `PORT`).
    pub fn start(name: &str, port: u16, discovery_port: u16) -> Result<Lan, String> {
        Self::start_with_waker(name, port, discovery_port, Arc::new(|| {}))
    }

    /// Eins og `start`, en `wake` er kallað þegar eitthvað berst (svo forritið teikni strax,
    /// líka þegar það er í bakgrunni).
    pub fn start_with_waker(name: &str, port: u16, discovery_port: u16, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Lan, String> {
        let socket = UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))).map_err(|e| e.to_string())?;
        socket.set_broadcast(true).map_err(|e| e.to_string())?;
        socket.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            socket,
            me: crate::review::new_id(name),
            my_port: port,
            discovery_port,
            name: Mutex::new(name.to_string()),
            peers: Mutex::new(HashMap::new()),
            acks: Mutex::new(HashSet::new()),
        });
        let (in_tx, incoming) = channel();
        let (cmd_tx, commands) = channel::<(String, String)>();
        let (delivery_tx, deliveries) = channel();

        // Móttaka
        let s = shared.clone();
        let wake_recv = wake.clone();
        std::thread::Builder::new()
            .name("reelnotes-lan-recv".into())
            .spawn(move || {
                let mut buf = vec![0u8; 16 * 1024];
                let mut seen_pings: Vec<String> = vec![];
                loop {
                    let Ok((n, from)) = s.socket.recv_from(&mut buf) else { continue };
                    let Ok(p) = serde_json::from_slice::<Packet>(&buf[..n]) else { continue };
                    if p.app != APP || p.id == s.me {
                        continue;
                    }
                    // Skipun frá ReelNotes á sömu tölvu (bara tekið við frá tölvunni sjálfri).
                    if p.kind == "cmd" {
                        if let (true, Some(c), Some(path)) = (from.ip().is_loopback(), p.cmd.clone(), p.path.clone()) {
                            let mut ack = s.packet("ack");
                            ack.ack = Some(format!("cmd:{path}"));
                            s.send(&ack, SocketAddr::new(from.ip(), if p.port > 0 { p.port } else { from.port() }));
                            let _ = cmd_tx.send((c, path));
                            wake_recv();
                        }
                        continue;
                    }
                    // svarað á portið sem hin tölvan sagðist hlusta á
                    let back = SocketAddr::new(from.ip(), if p.port > 0 { p.port } else { from.port() });
                    match p.kind.as_str() {
                        "hello" => {
                            s.peers.lock().unwrap().insert(p.id.clone(), Peer { name: p.name.clone(), addr: back, seen: Instant::now() });
                            if !p.reply {
                                let mut r = s.packet("hello");
                                r.reply = true;
                                s.send(&r, back);
                            }
                        }
                        "bye" => {
                            s.peers.lock().unwrap().remove(&p.id);
                        }
                        "ping" => {
                            let Some(mut ping) = p.ping.clone() else { continue };
                            let mut ack = s.packet("ack");
                            ack.ack = Some(ping.id.clone());
                            s.send(&ack, back);
                            s.peers.lock().unwrap().insert(p.id.clone(), Peer { name: p.name.clone(), addr: back, seen: Instant::now() });
                            // sama ping getur borist oftar en einu sinni (endursending)
                            if seen_pings.contains(&ping.id) {
                                continue;
                            }
                            seen_pings.push(ping.id.clone());
                            if seen_pings.len() > 500 {
                                seen_pings.remove(0);
                            }
                            // tími móttökunnar, svo klukkuskekkja milli tölva skipti ekki máli
                            ping.created = crate::review::now_secs();
                            ping.text = ping.text.chars().take(500).collect();
                            if in_tx.send(ping).is_err() {
                                break;
                            }
                            wake_recv();
                        }
                        "ack" => {
                            if let Some(a) = p.ack {
                                s.acks.lock().unwrap().insert(a);
                            }
                        }
                        _ => {}
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        // Tilkynningar
        let s = shared.clone();
        std::thread::Builder::new()
            .name("reelnotes-lan-announce".into())
            .spawn(move || loop {
                s.broadcast(&s.packet("hello"));
                s.peers.lock().unwrap().retain(|_, p| p.seen.elapsed() < FORGET_AFTER);
                std::thread::sleep(ANNOUNCE_EVERY);
            })
            .map_err(|e| e.to_string())?;

        Ok(Lan { shared, incoming, commands, deliveries, delivery_tx, wake })
    }

    /// Ef ReelNotes er þegar opið á þessari tölvu: senda því skipunina („open“/„puls“ og slóð)
    /// og skila `true`, svo nýja eintakið geti lokað sér í stað þess að opna annan glugga.
    pub fn forward_to_running(cmd: &str, path: &str) -> bool {
        Self::forward_to(PORT, cmd, path)
    }

    pub fn forward_to(target_port: u16, cmd: &str, path: &str) -> bool {
        let Ok(sock) = UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))) else { return false };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
        let port = sock.local_addr().map(|a| a.port()).unwrap_or(0);
        let p = Packet {
            app: APP.into(),
            kind: "cmd".into(),
            id: format!("forward-{}", std::process::id()),
            name: String::new(),
            port,
            reply: false,
            ping: None,
            ack: None,
            cmd: Some(cmd.into()),
            path: Some(path.into()),
        };
        let Ok(bytes) = serde_json::to_vec(&p) else { return false };
        let want = format!("cmd:{path}");
        let mut buf = vec![0u8; 4096];
        for _ in 0..3 {
            let _ = sock.send_to(&bytes, SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, target_port)));
            while let Ok((n, _)) = sock.recv_from(&mut buf) {
                if let Ok(a) = serde_json::from_slice::<Packet>(&buf[..n]) {
                    if a.kind == "ack" && a.ack.as_deref() == Some(want.as_str()) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn set_name(&self, name: &str) {
        let mut n = self.shared.name.lock().unwrap();
        if *n != name {
            *n = name.to_string();
            drop(n);
            self.shared.broadcast(&self.shared.packet("hello"));
        }
    }

    /// Nöfn þeirra sem eru með ReelNotes opið á netinu núna (ekki ég).
    pub fn online(&self) -> Vec<String> {
        let me = self.shared.name.lock().unwrap().clone();
        let mut v: Vec<String> = vec![];
        for p in self.shared.peers.lock().unwrap().values() {
            if p.seen.elapsed() < FORGET_AFTER && !same_user(&p.name, &me) && !v.iter().any(|x| same_user(x, &p.name)) {
                v.push(p.name.clone());
            }
        }
        v.sort_by_key(|n| n.to_lowercase());
        v
    }

    pub fn is_online(&self, name: &str) -> bool {
        self.online().iter().any(|n| same_user(n, name))
    }

    /// Sendir pingin beint til viðtakenda sem eru á netinu (í bakgrunni). Niðurstaðan kemur í
    /// `deliveries`: hverjir staðfestu móttöku og hverjir eru ekki á netinu.
    pub fn send_pings(&self, pings: Vec<Ping>) {
        let s = self.shared.clone();
        let tx = self.delivery_tx.clone();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let mut d = Delivery { delivered: vec![], offline: vec![], delivered_ids: vec![], undelivered: vec![] };
            for ping in pings {
                let targets: Vec<SocketAddr> = s.peers.lock().unwrap().values().filter(|p| same_user(&p.name, &ping.to)).map(|p| p.addr).collect();
                let mut ok = false;
                if !targets.is_empty() {
                    let mut pk = s.packet("ping");
                    pk.ping = Some(ping.clone());
                    // allt að 5 tilraunir; hætt um leið og staðfesting berst
                    'tries: for _ in 0..5 {
                        for t in &targets {
                            s.send(&pk, *t);
                        }
                        for _ in 0..8 {
                            std::thread::sleep(Duration::from_millis(50));
                            if s.acks.lock().unwrap().remove(&ping.id) {
                                ok = true;
                                break 'tries;
                            }
                        }
                    }
                }
                if ok {
                    d.delivered.push(ping.to.clone());
                    d.delivered_ids.push(ping.id.clone());
                } else {
                    d.offline.push(ping.to.clone());
                    d.undelivered.push(ping);
                }
            }
            let _ = tx.send(d);
            wake();
        });
    }

    /// Kveðja þegar forritinu er lokað, svo aðrir sjái strax að ég er farinn.
    pub fn bye(&self) {
        self.shared.broadcast(&self.shared.packet("bye"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ping(to: &str, id: &str) -> Ping {
        Ping { id: id.into(), from: "Anna".into(), to: to.into(), video: "C:\\x.mp4".into(), rel: None, frame: Some(5), text: "Laga litinn".into(), created: 1 }
    }

    #[test]
    fn second_launch_hands_file_to_running_copy() {
        let port = 47971;
        let running = Lan::start("Anna", port, port).unwrap();
        assert!(Lan::forward_to(port, "puls", r"C:\Verk\klippa.mp4"), "the running copy didn't answer");
        let (cmd, path) = running.commands.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(cmd, "puls");
        assert_eq!(path, r"C:\Verk\klippa.mp4");
        // enginn að hlusta: skilar false (og nýtt eintak opnast)
        assert!(!Lan::forward_to(47972, "open", "x.mp4"));
    }

    #[test]
    fn two_computers_find_each_other_and_ping() {
        // tvö eintök á sömu tölvu, á sitt hvoru portinu (Anna tilkynnir sig á porti Jóns)
        let (pj, pa) = (47951, 47952);
        let jon = Lan::start("Jón", pj, pj).unwrap();
        let anna = Lan::start("Anna", pa, pj).unwrap();
        let t = Instant::now();
        while !(anna.is_online("jón") && jon.is_online("Anna")) && t.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(anna.is_online("Jón"), "Anna sér ekki Jón: {:?}", anna.online());
        assert!(jon.is_online("Anna"), "Jón sér ekki Önnu: {:?}", jon.online());
        anna.send_pings(vec![ping("Jón", "p1"), ping("Gunnar", "p2")]);
        let got = jon.incoming.recv_timeout(Duration::from_secs(5)).expect("ping barst ekki");
        assert_eq!(got.text, "Laga litinn");
        assert_eq!(got.frame, Some(5));
        let d = anna.deliveries.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(d.delivered, vec!["Jón".to_string()]);
        assert_eq!(d.offline, vec!["Gunnar".to_string()]);
        anna.bye();
    }
}
