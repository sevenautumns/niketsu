//! The lab: a network of Linux namespaces with the kernel's NAT, made by
//! `patchbay`, behind the names of [`Net`] and [`Home`]. The relay stands in
//! the open; a home is a router of its own with a device for each peer, and
//! a peer's core runs on its device's thread. Nothing of it touches the
//! machine's own network: the test binary is in a user namespace of its own.

use std::fmt;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::time::Duration;

use patchbay::{Device, Firewall, IpSupport, LinkCondition, LinkDirection, Router};
use tokio::net::UdpSocket;
use tokio::sync::{MappedMutexGuard, Mutex, MutexGuard};
use tokio::time::timeout;

use super::{Home, Net};
use crate::relay::Relay;

/// What a home's router does to what goes through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nat {
    /// No NAT: the home's devices have addresses of the internet and
    /// anyone reaches them, as a server in a data centre.
    Open,
    /// A home's router as most are: what goes out leaves from one port,
    /// whoever it goes to, and only those it was sent to get in. A hole is
    /// punched through two of them.
    Home,
    /// A router of a company or of a phone's carrier: each destination sees
    /// another port, so no hole is punched through two of them.
    Symmetric,
    /// A home's router as [`Nat::Home`], which also remembers a packet that
    /// came to it unasked, as some do: what its device sends afterwards to
    /// where that packet came from leaves from another port, which the NAT
    /// on the other side was not opened for. So what opens the NAT of the
    /// other side must die before it gets here, see [`Home::hops`].
    Remembering,
}

impl Nat {
    /// What `patchbay` calls it: `Moderate` keeps the port for every
    /// destination, as a home's router does; `Strict` does not.
    fn of_patchbay(self) -> Option<patchbay::Nat> {
        match self {
            Nat::Open => None,
            Nat::Home | Nat::Remembering => Some(patchbay::Nat::Moderate),
            Nat::Symmetric => Some(patchbay::Nat::Strict),
        }
    }
}

/// The line between a device and its home's router, the same both ways.
/// The default is a clean one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Link {
    /// How long a packet takes, one way.
    pub delay: Duration,
    /// How much `delay` varies, either way.
    pub jitter: Duration,
    /// How many of a hundred packets are lost, each by itself.
    pub loss: f32,
    /// How many kilobits a second get through; `None` for as many as the
    /// machine carries.
    pub rate: Option<u32>,
}

impl Link {
    /// A phone's 3G on a train.
    pub fn phone_on_a_train() -> Self {
        Self {
            delay: Duration::from_millis(80),
            jitter: Duration::from_millis(25),
            loss: 0.5,
            rate: Some(3_000),
        }
    }

    fn condition(self) -> LinkCondition {
        let ms = |time: Duration| u32::try_from(time.as_millis()).unwrap_or(u32::MAX);
        let condition = LinkCondition::new()
            .latency_ms(ms(self.delay))
            .jitter_ms(ms(self.jitter))
            .random_loss(self.loss);
        match self.rate {
            Some(kbit) => condition.rate_kbit(kbit),
            None => condition,
        }
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Link::default() {
            return write!(f, "clean");
        }
        write!(
            f,
            "{:?} ± {:?}, {} % lost",
            self.delay, self.jitter, self.loss
        )?;
        match self.rate {
            Some(kbit) => write!(f, ", {kbit} kbit/s"),
            None => Ok(()),
        }
    }
}

/// Whether the test binary asked for its user namespace before any thread
/// existed.
static ENTERED: AtomicBool = AtomicBool::new(false);

/// Enters a user namespace of its own, in which the lab is made without
/// root. The lab's test binary calls it from a `#[ctor::ctor(unsafe)]`
/// function, before the test runner starts a thread: a process with threads
/// cannot enter one. Where it fails, [`Net::lab`] says why.
pub fn enter_user_namespace() {
    ENTERED.store(true, Ordering::Relaxed);
    patchbay::init_userns().ok();
}

/// What the lab asks of the kernel: built in, loaded, or there to be loaded.
const MODULES: [&str; 5] = ["bridge", "veth", "sch_netem", "sch_tbf", "nf_tables"];

/// Why this machine cannot make the lab, in one line; `None` where it can.
fn cannot() -> Option<String> {
    if !ENTERED.load(Ordering::Relaxed) {
        return Some(
            "the lab's test binary enters a user namespace before any thread exists: \
             call niketsu_testlab::enter_user_namespace() from a #[ctor::ctor(unsafe)] function"
                .into(),
        );
    }
    if let Err(error) = patchbay::init_userns() {
        return Some(format!(
            "no user namespace for the lab ({error:#}): look at the sysctls \
             user.max_user_namespaces, kernel.unprivileged_userns_clone and \
             kernel.apparmor_restrict_unprivileged_userns"
        ));
    }
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let release = release.trim();
    let missing: Vec<_> = MODULES
        .into_iter()
        .filter(|module| !loadable(module, release))
        .collect();
    if !missing.is_empty() {
        let gone = match Path::new("/lib/modules").join(release).exists() {
            true => String::new(),
            false => format!(
                ": /lib/modules/{release} is gone, as after an update of the kernel; reboot"
            ),
        };
        return Some(format!(
            "the kernel cannot load {} for the lab{gone}",
            missing.join(", ")
        ));
    }
    let tools: Vec<_> = ["nft", "tc", "ip"]
        .into_iter()
        .filter(|tool| !on_path(tool))
        .collect();
    if !tools.is_empty() {
        return Some(format!(
            "the lab needs {} on the PATH, of nftables and iproute2, which the dev shell has",
            tools.join(" and ")
        ));
    }
    None
}

/// Whether the kernel has `module` or can load it, as `modinfo` finds it.
fn loadable(module: &str, release: &str) -> bool {
    let is_it = |line: &str| {
        let path = line.split(':').next().unwrap_or_default();
        let file = path.rsplit('/').next().unwrap_or_default();
        file.split('.').next().unwrap_or_default().replace('-', "_") == module
    };
    // NixOS keeps them where its booted system is
    let roots = [
        "/lib/modules",
        "/run/booted-system/kernel-modules/lib/modules",
    ];
    let listed = |list: &str| {
        roots.iter().any(|root| {
            let text = std::fs::read_to_string(Path::new(root).join(release).join(list));
            text.is_ok_and(|text| text.lines().any(is_it))
        })
    };
    Path::new("/sys/module").join(module).exists()
        || listed("modules.builtin")
        || listed("modules.dep")
}

fn on_path(tool: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| dir.join(tool).is_file())
}

/// The lab of a scenario: the relay's device in the open, and how many
/// homes there are.
pub(super) struct Lab {
    lab: patchbay::Lab,
    relay: Device,
    /// Where the relay is on IPv6, in [`Net::lab_with_ipv6`].
    relay_v6: Option<Ipv6Addr>,
    homes: AtomicUsize,
}

impl Lab {
    /// A home that is not built until something stands in it.
    pub(super) fn home(self: &Arc<Self>) -> Place {
        Place {
            lab: self.clone(),
            nat: Nat::Home,
            link: Link::default(),
            outer: None,
            hops: 0,
            ipv6: false,
            built: Arc::default(),
        }
    }
}

impl Net {
    /// A network of routers. The relay stands in the open, and each home
    /// behind a router of its own, [`Nat::Home`] with a clean link unless
    /// [`Home::behind`] and [`Home::over`] say otherwise. Every peer logs to
    /// stderr, each line with its name, and each home says what it is as it
    /// is made.
    ///
    /// Only in a test binary that called [`enter_user_namespace`]. Where
    /// the machine cannot make the lab, it panics with one line that says
    /// why: a test of the lab never passes without having run.
    pub async fn lab() -> Self {
        Self::lab_with_the_relay_over(Link::default()).await
    }

    /// Like [`Net::lab`], with the relay over `link` to every home: a
    /// relay far away, as one on another continent.
    pub async fn lab_with_the_relay_over(link: Link) -> Self {
        Self::made(link, false).await
    }

    /// Like [`Net::lab`], whose internet carries IPv6 as well: the relay
    /// has an address of either family, and a home may be on IPv6 alone,
    /// see [`Home::on_ipv6`].
    pub async fn lab_with_ipv6() -> Self {
        Self::made(Link::default(), true).await
    }

    async fn made(link: Link, ipv6: bool) -> Self {
        if let Some(why) = cannot() {
            panic!("{why}");
        }
        crate::log(true);
        let lab = patchbay::Lab::new()
            .await
            .unwrap_or_else(|error| panic!("the lab could not be made: {error:#}"));
        keep_the_bridges("the internet", |ip| lab.ix().spawn_command_sync(ip));
        let mut internet = lab.add_router("internet");
        if ipv6 {
            internet = internet.ip_support(IpSupport::DualStack);
        }
        let internet = internet.build().await.unwrap();
        keep_the_bridges("the internet's router", |ip| {
            internet.spawn_command_sync(ip)
        });
        let device = lab.add_device("relay").uplink(internet.id()).build();
        let device = device.await.unwrap();
        if link != Link::default() {
            let line = device.default_iface().unwrap();
            let set = line.set_condition(link.condition(), LinkDirection::Both);
            set.await
                .unwrap_or_else(|error| panic!("the relay's link: {error:#}"));
        }
        let ip = device.ip().unwrap();
        let relay_v6 = match ipv6 {
            true => Some(device.ip6().expect("the relay has no IPv6 address")),
            false => None,
        };
        let start = move |_| async move {
            named("relay");
            Relay::start().at(ip)
        };
        let relay = device.spawn(start).unwrap().await.unwrap();
        let v6 = match relay_v6 {
            Some(v6) => format!(" and {v6}"),
            None => String::new(),
        };
        eprintln!(
            "lab: the relay in the open at {}{v6}, its link {link}",
            relay.addr
        );
        let lab = Lab {
            lab,
            relay: device,
            relay_v6,
            homes: AtomicUsize::new(0),
        };
        Self {
            relay,
            lab: Some(Arc::new(lab)),
        }
    }
}

/// How many bridges this process gave an address.
static BRIDGES: AtomicU16 = AtomicU16::new(0);

/// Gives every bridge of one network namespace an address that it keeps,
/// before anything is plugged into it; `run` starts a command there.
///
/// A bridge of Linux that was given none takes the lowest address of its
/// ports, so it changes its own whenever what is plugged in has a lower
/// one, and tells nobody. The routers stand at one bridge and send to the
/// internet through it, and a home's devices to their router through the
/// home's: with a second home made, the first went on sending to an address
/// that was no longer there, one time in three, and was cut off from the
/// relay for longer than a scenario waits.
fn keep_the_bridges<E: fmt::Display>(of: &str, run: impl Fn(Command) -> Result<Child, E>) {
    let ip = |args: &[&str]| command(of, "ip", args, &run);
    let bridges = ip(&["-br", "link", "show", "type", "bridge"]);
    let bridges: Vec<_> = bridges
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(!bridges.is_empty(), "{of} has no bridge to plug into");
    for bridge in bridges {
        let [high, low] = BRIDGES.fetch_add(1, Ordering::Relaxed).to_be_bytes();
        // an address of nobody's making, as it is this lab's alone
        let address = format!("02:00:00:00:{high:02x}:{low:02x}");
        ip(&["link", "set", "dev", bridge, "address", &address]);
    }
}

/// Runs `program` with `args` where `run` starts it, in the namespace of
/// `of`, and gives what it wrote; panics with what it said where it fails.
fn command<E: fmt::Display>(
    of: &str,
    program: &str,
    args: &[&str],
    run: impl Fn(Command) -> Result<Child, E>,
) -> String {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child =
        run(command).unwrap_or_else(|error| panic!("{of}: {program} did not start: {error:#}"));
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{of}: {program} {args:?}: {said}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// From here on what this thread logs is `name`'s.
fn named(name: &str) {
    crate::WHOSE.set(Some(name.to_string()));
}

/// A home in the lab: its router, made with the first device that stands
/// in it, and a device for each peer.
#[derive(Clone)]
pub(super) struct Place {
    lab: Arc<Lab>,
    nat: Nat,
    link: Link,
    /// The home whose router this one's stands behind; the internet's
    /// router if none.
    outer: Option<Box<Place>>,
    /// How many routers stand between the home's router and the internet.
    hops: usize,
    /// Whether the home is on IPv6 alone.
    ipv6: bool,
    built: Arc<Mutex<Option<Built>>>,
}

struct Built {
    name: String,
    router: Router,
    devices: Vec<Device>,
    /// How many peers stand in it: the next takes the device of that number.
    peers: usize,
}

impl Place {
    async fn built(&self) -> MappedMutexGuard<'_, Built> {
        let mut built = self.built.lock().await;
        if built.is_none() {
            *built = Some(self.build().await);
        }
        MutexGuard::map(built, |built| built.as_mut().unwrap())
    }

    async fn build(&self) -> Built {
        let lab = &self.lab;
        let name = format!("home{}", lab.homes.fetch_add(1, Ordering::Relaxed) + 1);
        let mut router = lab.lab.add_router(&name);
        if self.ipv6 {
            assert_eq!(self.nat, Nat::Home, "a home on IPv6 has no NAT");
            // what a router for IPv6 does in place of a NAT
            router = router
                .ip_support(IpSupport::V6Only)
                .firewall(Firewall::BlockInbound);
        } else if let Some(nat) = self.nat.of_patchbay() {
            router = router.nat(nat);
        }
        let mut within = String::new();
        if let Some(outer) = &self.outer {
            // the outer router first, which has to be there to stand in
            let outer = Box::pin(outer.built()).await;
            router = router.upstream(outer.router.id());
            within = format!(" within {}", outer.name);
        } else if self.hops > 0 {
            let hop = self.hops_before(&name).await;
            router = router.upstream(hop.id());
            within = format!(", {} routers from the internet", self.hops);
        }
        let router = router.build().await;
        let router = router.unwrap_or_else(|error| panic!("{name}'s router: {error:#}"));
        keep_the_bridges(&name, |ip| router.spawn_command_sync(ip));
        let outside = match self.ipv6 {
            true => IpAddr::from(router.uplink_ip_v6().unwrap()),
            false => IpAddr::from(router.uplink_ip().unwrap()),
        };
        if self.nat == Nat::Remembering {
            remember_early_packets(&name, &router, outside);
        }
        let (nat, link) = (self.nat, self.link);
        let nat = match self.ipv6 {
            true => "no NAT, on IPv6 alone,".to_string(),
            false => format!("Nat::{nat:?}"),
        };
        eprintln!("lab: {name} behind {nat} at {outside}{within}, its link {link}");
        Built {
            name,
            router,
            devices: Vec::new(),
            peers: 0,
        }
    }

    /// `self.hops` routers in a row, without NAT, between the internet and
    /// the router of the home `name`, and the last of them, behind which
    /// that router stands. Each takes one from the TTL of what passes it.
    async fn hops_before(&self, name: &str) -> Router {
        assert!(!self.ipv6, "the routers in a row are for IPv4");
        let lab = &self.lab.lab;
        let mut row: Vec<Router> = Vec::new();
        for n in 1..=self.hops {
            let hop_name = format!("{name}-hop{n}");
            let mut hop = lab.add_router(&hop_name);
            if let Some(before) = row.last() {
                hop = hop.upstream(before.id());
            }
            let hop = hop.build().await;
            let hop = hop.unwrap_or_else(|error| panic!("{hop_name}: {error:#}"));
            keep_the_bridges(&hop_name, |ip| hop.spawn_command_sync(ip));
            // patchbay routes to what stands behind a router only from the
            // router before it, and from the internet only to what stands
            // behind the first of the row: the rest of the way back
            if let Some(first) = row.first() {
                let behind = hop.downstream_cidr().unwrap().to_string();
                let via = first.uplink_ip().unwrap().to_string();
                let route = ["route", "add", &behind, "via", &via];
                command(&hop_name, "ip", &route, |ip| {
                    lab.ix().spawn_command_sync(ip)
                });
                for (router, next) in row.iter().zip(row.iter().skip(1)) {
                    let via = next.uplink_ip().unwrap().to_string();
                    let route = ["route", "add", &behind, "via", &via];
                    command(&hop_name, "ip", &route, |ip| router.spawn_command_sync(ip));
                }
            }
            row.push(hop);
        }
        row.pop().expect("a row of no routers")
    }

    /// The `n`th device of the home, made with those before it.
    async fn device(&self, n: usize) -> Device {
        let mut built = self.built().await;
        while built.devices.len() <= n {
            let name = format!("{}-{}", built.name, built.devices.len() + 1);
            let device = self.lab.lab.add_device(&name).uplink(built.router.id());
            let device = device.build().await;
            let device = device.unwrap_or_else(|error| panic!("{name}: {error:#}"));
            if self.link != Link::default() {
                set_link(&device, self.link).await;
            }
            built.devices.push(device);
        }
        built.devices[n].clone()
    }

    /// Runs `start` on the device of the next peer that stands in the home.
    pub(super) async fn run<T, F>(
        &self,
        name: &str,
        start: impl FnOnce() -> F + Send + 'static,
    ) -> T
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let next = {
            let mut built = self.built().await;
            built.peers += 1;
            built.peers - 1
        };
        let device = self.device(next).await;
        let ip = match device.ip() {
            Some(ip) => IpAddr::from(ip),
            // in a home on IPv6 alone
            None => IpAddr::from(device.ip6().unwrap()),
        };
        eprintln!("lab: {name} stands in {} at {ip}", self.built().await.name);
        let owner = name.to_string();
        let run = move |_| async move {
            named(&owner);
            start().await
        };
        let started = device.spawn(run).expect("the device has no thread").await;
        started.unwrap_or_else(|error| match error.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            Err(error) => panic!("{name} never started: {error}"),
        })
    }
}

/// How long a datagram that is let through takes at most.
const ARRIVES: Duration = Duration::from_millis(500);

impl Home {
    /// The same home behind a router that does what `nat` says. Only the
    /// lab has routers: on loopback this is a mistake of the scenario and
    /// panics, as do the other ways of the lab below.
    pub fn behind(mut self, nat: Nat) -> Self {
        let place = self.in_lab_mut("a NAT");
        place.nat = nat;
        self
    }

    /// The same home, whose devices each reach its router over `link`.
    pub fn over(mut self, link: Link) -> Self {
        let place = self.in_lab_mut("a link");
        place.link = link;
        self
    }

    /// The same home, whose peers placed from here on look for others in
    /// it by mDNS, as a desktop does. Only in the lab: on loopback they
    /// would find what else runs on the machine's network.
    pub fn with_mdns(mut self) -> Self {
        self.in_lab("mDNS");
        self.mdns = true;
        self
    }

    /// The same home, whose router stands `n` routers from the internet,
    /// as most homes do: each takes one from the TTL of what passes it, so
    /// a packet sent with a short one dies on the way to another home.
    /// Without them a home's router stands right at the internet.
    pub fn hops(mut self, n: usize) -> Self {
        let place = self.in_lab_mut("routers in a row");
        place.hops = n;
        self
    }

    /// The same home on IPv6 alone, as some carriers' are: its devices have
    /// no IPv4 address and reach the relay at its IPv6 one. IPv6 has no
    /// NAT: the router lets in only what answers what went out, as one for
    /// IPv6 does. Only in [`Net::lab_with_ipv6`].
    pub fn on_ipv6(mut self) -> Self {
        let place = self.in_lab_mut("IPv6");
        let relay = place.lab.relay_v6;
        let relay = relay.unwrap_or_else(|| panic!("IPv6 is the lab's of Net::lab_with_ipv6()"));
        place.ipv6 = true;
        self.relay.set_ip(relay.into());
        self
    }

    /// The same home, whose router stands in `outer`, behind its router:
    /// two NATs in a row, as a flat's router behind the building's or a
    /// phone carrier's.
    pub fn within(mut self, outer: &Home) -> Self {
        let outer = outer.in_lab("a home around another").clone();
        let place = self.in_lab_mut("a home around another");
        place.outer = Some(Box::new(outer));
        self
    }

    /// Cuts the home off: all that its devices send or are sent is lost,
    /// as when its line to the internet drops while they stay on their
    /// Wi-Fi. Nothing on them notices but that no answer comes.
    pub async fn cut(&self) {
        let place = self.in_lab("a cut");
        let lost = Link {
            loss: 100.0,
            ..place.link
        };
        let built = place.built().await;
        for device in built.devices.iter() {
            set_link(device, lost).await;
        }
        eprintln!("lab: {} is cut off", built.name);
    }

    /// Puts back the line that [`Home::cut`] took.
    pub async fn mend(&self) {
        let place = self.in_lab("a mended line");
        let built = place.built().await;
        for device in built.devices.iter() {
            set_link(device, place.link).await;
        }
        eprintln!("lab: {} is back", built.name);
    }

    /// Carries every device of this home to the router of `other`, as a
    /// laptop taken to a friend's: each gets an address there, and the way
    /// back to the one it had is gone.
    pub async fn moves_to(&self, other: &Home) {
        let (to, name) = {
            let other = other.in_lab("a move").built().await;
            (other.router.id(), other.name.clone())
        };
        let built = self.in_lab("a move").built().await;
        for device in built.devices.iter() {
            let line = device.default_iface().unwrap();
            let moved = line.replug(to).await;
            moved.unwrap_or_else(|error| panic!("{}'s move: {error:#}", device.name()));
            let (from, at) = (&built.name, device.ip().unwrap());
            eprintln!(
                "lab: {} moves from {from} to {name}, at {at}",
                device.name()
            );
        }
    }

    /// Whether what a device of this home sends reaches the relay, on
    /// IPv6 where the home is on IPv6. Over a link that loses it is asked
    /// a few times: the device's first question for its router's address
    /// may be lost, which it asks again only after a second, and all that
    /// was sent meanwhile waits for the answer.
    pub async fn reaches_the_relay(&self) -> bool {
        let place = self.in_lab("the relay's address");
        let from = place.device(0).await;
        let relay = &place.lab.relay;
        let at = match place.ipv6 {
            true => IpAddr::from(relay.ip6().unwrap()),
            false => IpAddr::from(relay.ip().unwrap()),
        };
        let asked = if place.link.loss > 0.0 { 6 } else { 1 };
        for _ in 0..asked {
            if reaches(&from, relay, at).await {
                return true;
            }
        }
        false
    }

    /// Whether a device of this home has an address of IPv4.
    pub async fn has_ipv4(&self) -> bool {
        let place = self.in_lab("an address");
        place.device(0).await.ip().is_some()
    }

    /// Whether a packet that a device of `from` sends with a TTL of `ttl`
    /// arrives at the router of this home, at its address on the internet:
    /// one that dies on the way does not.
    pub async fn is_reached_by_a_packet_from(&self, from: &Home, ttl: u32) -> bool {
        let router = self.in_lab("a TTL").built().await.router.clone();
        let outside = router.uplink_ip().unwrap();
        let bind = move |_| async move { UdpSocket::bind((outside, 0)).await.unwrap() };
        let listening = router.spawn(bind).unwrap().await.unwrap();
        let at = listening.local_addr().unwrap();
        let (socket, _) = socket_on(&from.in_lab("a TTL").device(0).await).await;
        socket.set_ttl(ttl).unwrap();
        knock(&socket, &[at]).await;
        heard(&listening).await.is_some()
    }

    /// Whether the router of this home remembers a packet that came to it
    /// unasked, at the port it opened for its device: what the device sends
    /// afterwards to where that packet came from leaves from another port.
    pub async fn remembers_an_early_packet(&self) -> bool {
        let place = self.in_lab("an early packet");
        let relay = &place.lab.relay;
        let (first, at_first) = socket_on(relay).await;
        let (early, at_early) = socket_on(relay).await;
        let (from, _) = socket_on(&place.device(0).await).await;
        knock(&from, &[at_first]).await;
        let opened = heard(&first).await;
        let opened = opened.unwrap_or_else(|| panic!("the relay did not hear the home"));
        knock(&early, &[opened]).await;
        // on the same way after the early packets, so it comes after them
        knock(&first, &[opened]).await;
        let answered = heard(&from).await;
        answered.unwrap_or_else(|| panic!("the home did not hear the relay's answer"));
        knock(&from, &[at_early]).await;
        let later = heard(&early).await;
        let later = later.unwrap_or_else(|| panic!("the relay did not hear the home"));
        later.port() != opened.port()
    }

    /// Whether what one socket of a device of this home sends to two
    /// ports of the relay leaves its router from one port: a hole is punched
    /// to the port the relay saw only then.
    pub async fn is_seen_at_one_port(&self) -> bool {
        let place = self.in_lab("a port");
        let relay = &place.lab.relay;
        let (first, at_first) = socket_on(relay).await;
        let (second, at_second) = socket_on(relay).await;
        let (from, _) = socket_on(&place.device(0).await).await;
        knock(&from, &[at_first, at_second]).await;
        match (heard(&first).await, heard(&second).await) {
            (Some(first), Some(second)) => first.port() == second.port(),
            _ => panic!("the relay did not hear the home"),
        }
    }

    /// Whether the relay sees what a device of this home sends come from
    /// the address of `other`'s router: the last on its way out.
    pub async fn is_seen_at_the_router_of(&self, other: &Home) -> bool {
        let place = self.in_lab("an address");
        let (listening, at) = socket_on(&place.lab.relay).await;
        let (from, _) = socket_on(&place.device(0).await).await;
        knock(&from, &[at]).await;
        let seen = heard(&listening).await;
        let seen = seen.unwrap_or_else(|| panic!("the relay did not hear the home"));
        let router = other.in_lab("an address").built().await.router.uplink_ip();
        seen.ip() == IpAddr::from(router.unwrap())
    }

    /// Whether one device of this home reaches another at the address and
    /// port their router opened for the other toward the relay, where a
    /// hole punched between two peers of one home goes.
    pub async fn hairpins(&self) -> bool {
        let place = self.in_lab("a hairpin");
        let (first, second) = (place.device(0).await, place.device(1).await);
        let (relays, at) = socket_on(&place.lab.relay).await;
        let (opened, _) = socket_on(&second).await;
        knock(&opened, &[at]).await;
        let outside = heard(&relays).await;
        let outside = outside.unwrap_or_else(|| panic!("the relay did not hear the home"));
        let (from, _) = socket_on(&first).await;
        knock(&from, &[outside]).await;
        heard(&opened).await.is_some()
    }

    /// Whether what a device of this home sends to a device of `other`, at
    /// that device's own address, reaches it; on IPv6 where `other` is on
    /// IPv6.
    pub async fn reaches(&self, other: &Home) -> bool {
        let from = self.in_lab("a datagram").device(0).await;
        let place = other.in_lab("a datagram");
        let to = place.device(0).await;
        let at = match place.ipv6 {
            true => IpAddr::from(to.ip6().unwrap()),
            false => IpAddr::from(to.ip().unwrap()),
        };
        reaches(&from, &to, at).await
    }

    /// Whether what a device of this home sends to the address that the
    /// router of `other` has on the internet reaches a device behind it.
    pub async fn reaches_the_router_of(&self, other: &Home) -> bool {
        let from = self.in_lab("a datagram").device(0).await;
        let place = other.in_lab("a datagram");
        let to = place.device(0).await;
        let outside = place.built().await.router.uplink_ip().unwrap();
        reaches(&from, &to, outside.into()).await
    }

    /// Whether what one device of this home sends to the group of mDNS
    /// reaches another device of it, from the first's address: what
    /// discovery in a local network needs.
    pub async fn hears_its_own_multicast(&self) -> bool {
        const MDNS: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
        let place = self.in_lab("multicast");
        let (first, second) = (place.device(0).await, place.device(1).await);
        let join = |_| async {
            let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 5353))
                .await
                .unwrap();
            socket
                .join_multicast_v4(MDNS, Ipv4Addr::UNSPECIFIED)
                .unwrap();
            socket
        };
        let listening = first.spawn(join).unwrap().await.unwrap();
        let ask = |_| async {
            let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
            socket.send_to(b"anyone?", (MDNS, 5353)).await.unwrap();
        };
        second.spawn(ask).unwrap().await.unwrap();
        let mut buf = [0; 16];
        match timeout(ARRIVES, listening.recv_from(&mut buf)).await {
            Ok(Ok((_, from))) => Some(from.ip()) == second.ip().map(Into::into),
            _ => false,
        }
    }

    fn in_lab(&self, asked: &str) -> &Place {
        self.lab.as_ref().unwrap_or_else(|| on_loopback(asked))
    }

    fn in_lab_mut(&mut self, asked: &str) -> &mut Place {
        let place = self.lab.as_mut().unwrap_or_else(|| on_loopback(asked));
        let unbuilt = place.built.try_lock().is_ok_and(|built| built.is_none());
        assert!(
            unbuilt,
            "{asked} is chosen before anyone stands in the home"
        );
        place
    }
}

fn on_loopback(asked: &str) -> ! {
    panic!(
        "{asked} is the lab's, and this home is on loopback, where every peer reaches every other: \
         place it in Net::lab()"
    )
}

/// Puts `link` between `device` and its router, in place of the one
/// before.
async fn set_link(device: &Device, link: Link) {
    let line = device.default_iface().unwrap();
    let set = match link == Link::default() {
        true => line.clear_condition(LinkDirection::Both).await,
        false => {
            let set = line.set_condition(link.condition(), LinkDirection::Both);
            set.await
        }
    };
    set.unwrap_or_else(|error| panic!("{}'s link: {error:#}", device.name()));
}

/// Whether a datagram that `from` sends to `at` arrives at a socket of
/// `to`, on the port that socket has, in the family of `at`.
async fn reaches(from: &Device, to: &Device, at: IpAddr) -> bool {
    let (listening, own) = socket_of(to, at.is_ipv6()).await;
    let (socket, _) = socket_of(from, at.is_ipv6()).await;
    knock(&socket, &[SocketAddr::new(at, own.port())]).await;
    heard(&listening).await.is_some()
}

/// A socket in `device`'s network, and where it is at its device's own
/// address: of IPv4, or of IPv6 where the device has none of IPv4. It is
/// used from any thread: it stays in that network.
async fn socket_on(device: &Device) -> (UdpSocket, SocketAddr) {
    socket_of(device, device.ip().is_none()).await
}

/// A socket of IPv6 or of IPv4 in `device`'s network, and where it is at
/// its device's own address of that family.
async fn socket_of(device: &Device, ipv6: bool) -> (UdpSocket, SocketAddr) {
    let any = match ipv6 {
        true => IpAddr::from(Ipv6Addr::UNSPECIFIED),
        false => IpAddr::from(Ipv4Addr::UNSPECIFIED),
    };
    let bind = move |_| async move { UdpSocket::bind((any, 0)).await.unwrap() };
    let socket = device.spawn(bind).unwrap().await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let own = match ipv6 {
        true => IpAddr::from(device.ip6().unwrap()),
        false => IpAddr::from(device.ip().unwrap()),
    };
    (socket, SocketAddr::new(own, port))
}

/// Makes `router`, a home's router at `outside`, remember a packet that
/// comes to it unasked, as [`Nat::Remembering`] says: it is no longer
/// handed on to the device the port was opened for, where the router
/// drops it as unasked and forgets it, but taken by the router itself,
/// which keeps it in its table of connections. What the device sends later
/// to where it came from then finds its port taken, and gets another.
fn remember_early_packets(name: &str, router: &Router, outside: IpAddr) {
    let outside = outside.to_string();
    let rule = [
        "insert",
        "rule",
        "ip",
        "nat",
        "prerouting",
        "ip",
        "daddr",
        &outside,
        "meta",
        "l4proto",
        "udp",
        "return",
    ];
    command(name, "nft", &rule, |nft| router.spawn_command_sync(nft));
}

/// Sends a few datagrams from `socket` to each of `to`.
async fn knock(socket: &UdpSocket, to: &[SocketAddr]) {
    for to in to {
        for _ in 0..3 {
            // refused where there is no way at all
            socket.send_to(b"knock", to).await.ok();
        }
    }
}

/// Where the first datagram that `socket` heard came from, if one came.
async fn heard(socket: &UdpSocket) -> Option<SocketAddr> {
    let mut buf = [0; 16];
    match timeout(ARRIVES, socket.recv_from(&mut buf)).await {
        Ok(Ok((_, from))) => Some(from),
        _ => None,
    }
}
