//! Is a VPN on? Asked only after YouTube refused a download and while the app waits for it. The system is asked
//! where traffic would go; no packet is sent, and nothing but the answer leaves this file. When in doubt it is
//! `Unknown`. On the phone Android says it (the plugin's `Vpn.kt`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vpn {
  On,
  Off,
  Unknown,
}

/// Whether the way to YouTube goes through a VPN now.
#[tauri::command]
pub async fn vpn_state(app: tauri::AppHandle) -> Vpn {
  #[cfg(mobile)]
  {
    use tauri_plugin_soundhood_ytdl::YtdlExt;
    tauri::async_runtime::spawn_blocking(move || app.ytdl().vpn_state())
      .await
      .ok()
      .and_then(|said| serde_json::from_value(said.into()).ok())
      .unwrap_or(Vpn::Unknown)
  }
  #[cfg(desktop)]
  {
    let _ = app;
    here()
  }
}

#[cfg(windows)]
fn here() -> Vpn {
  match windows::look() {
    Some((way, adapters)) => answer(way, &adapters),
    None => Vpn::Unknown,
  }
}

#[cfg(all(desktop, not(windows)))]
fn here() -> Vpn {
  Vpn::Unknown
}

/// A network adapter, as far as the rule looks at it.
#[cfg(any(windows, test))]
#[derive(Clone, Debug)]
struct Adapter {
  index: u32,
  /// Its IANA kind (`IF_TYPE_*`).
  kind: u32,
  /// What its driver calls itself.
  driver: String,
  /// A real device, not one that only exists in software.
  hardware: bool,
  /// Up, with a way to the internet of its own.
  online: bool,
}

/// Kinds that are a VPN's: WireGuard, Wintun and OpenVPN's newer driver; a tunnel; and Windows' own VPN.
#[cfg(any(windows, test))]
const PROP_VIRTUAL: u32 = 53;
#[cfg(any(windows, test))]
const TUNNEL: u32 = 131;
#[cfg(any(windows, test))]
const PPP: u32 = 23;

/// Drivers of VPNs that pass for a network card.
#[cfg(any(windows, test))]
const VPN_DRIVERS: &[&str] = &[
  "vpn",
  "wireguard",
  "wintun",
  "tap-",
  "nordlynx",
  "anyconnect",
  "cisco secure client",
  "pangp",
  "globalprotect",
  "fortinet virtual",
  "juniper networks virtual",
  "pulse secure",
  "check point virtual",
  "sonicwall",
  "hamachi",
  "zerotier",
  "tailscale",
  "tunnelbear",
  "private internet access",
  "mullvad",
  "surfshark",
  "windscribe",
  "cloudflare",
  "zscaler",
];

/// Software adapters that lead to the same connection as the PC's own card.
#[cfg(any(windows, test))]
const OTHER_DRIVERS: &[&str] = &[
  "hyper-v",
  "virtualbox",
  "vmware",
  "docker",
  "wsl",
  "multiplexor",
  "network bridge",
  "wi-fi direct",
  "bluetooth",
];

/// Windows' own tunnels for IPv6, which are no VPN.
#[cfg(any(windows, test))]
const IPV6_TUNNELS: &[&str] = &["teredo", "isatap", "6to4", "ip-https", "iphttps"];

/// The answer for `adapters`, of which number `way` is the one the way to YouTube goes through.
#[cfg(any(windows, test))]
fn answer(way: u32, adapters: &[Adapter]) -> Vpn {
  let Some(a) = adapters.iter().find(|a| a.index == way) else {
    return Vpn::Unknown;
  };
  let one_of = |a: &Adapter, names: &[&str]| {
    let driver = a.driver.to_lowercase();
    names.iter().any(|n| driver.contains(n))
  };
  let is_one_of = |names: &[&str]| one_of(a, names);
  // Another connection of the PC's own, maybe shared with a virtual machine, or in one.
  let own = |b: &Adapter| b.index != way && b.online && (b.hardware || one_of(b, OTHER_DRIVERS));
  if is_one_of(OTHER_DRIVERS) {
    return Vpn::Off;
  }
  match a.kind {
    PROP_VIRTUAL => Vpn::On,
    TUNNEL if is_one_of(IPV6_TUNNELS) => Vpn::Unknown,
    TUNNEL => Vpn::On,
    // A VPN runs over another connection. Without one the PC itself dials in: an old kind of internet connection.
    PPP if adapters.iter().any(own) => Vpn::On,
    PPP => Vpn::Unknown,
    _ if is_one_of(VPN_DRIVERS) => Vpn::On,
    _ if a.hardware => Vpn::Off,
    _ => Vpn::Unknown,
  }
}

#[cfg(windows)]
mod windows {
  use super::Adapter;
  use std::ptr::null;
  use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
  use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GetBestInterfaceEx, GetIfEntry2, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST,
    IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
  };
  use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
  use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6};

  /// Addresses of YouTube's, only to ask which way they would be reached.
  const YOUTUBE_4: [u8; 4] = [142, 250, 184, 238];
  const YOUTUBE_6: [u16; 8] = [0x2a00, 0x1450, 0x4003, 0x80e, 0, 0, 0, 0x200e];

  /// The number of the adapter the way to YouTube goes through, and every adapter. None: no way there (offline).
  pub fn look() -> Option<(u32, Vec<Adapter>)> {
    Some((way()?, adapters()?))
  }

  /// IPv4 decides: many VPNs carry only that and stop IPv6 without a change of its routes.
  fn way() -> Option<u32> {
    let mut v4 = SOCKADDR_IN {
      sin_family: AF_INET,
      ..Default::default()
    };
    v4.sin_addr.S_un.S_addr = u32::from_ne_bytes(YOUTUBE_4);
    let mut v6 = SOCKADDR_IN6 {
      sin6_family: AF_INET6,
      ..Default::default()
    };
    // SAFETY: the union is plain bytes; `Word` is in network order.
    v6.sin6_addr.u.Word = YOUTUBE_6.map(u16::to_be);
    // SAFETY: both are whole socket addresses of the family they name, alive for the call.
    unsafe { best((&raw const v4).cast()).or_else(|| best((&raw const v6).cast())) }
  }

  /// SAFETY: `to` points to a whole socket address of the family it names.
  unsafe fn best(to: *const SOCKADDR) -> Option<u32> {
    let mut index = 0;
    (unsafe { GetBestInterfaceEx(to, &mut index) } == NO_ERROR).then_some(index)
  }

  fn adapters() -> Option<Vec<Adapter>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
      | GAA_FLAG_SKIP_UNICAST
      | GAA_FLAG_SKIP_ANYCAST
      | GAA_FLAG_SKIP_MULTICAST
      | GAA_FLAG_SKIP_DNS_SERVER
      | GAA_FLAG_SKIP_FRIENDLY_NAME;
    let mut size = 32 * 1024u32;
    // It may need more room than it was given, and an adapter may come meanwhile.
    for _ in 0..4 {
      // u64s: the list starts aligned as its first entry asks.
      let mut room = vec![0u64; (size as usize).div_ceil(8)];
      let list: *mut IP_ADAPTER_ADDRESSES_LH = room.as_mut_ptr().cast();
      // SAFETY: `list` has room for `size` bytes.
      match unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC), flags, null(), list, &mut size) } {
        // SAFETY: filled in by the call; `room` outlives the reading.
        NO_ERROR => return Some(unsafe { read(list) }),
        ERROR_BUFFER_OVERFLOW => continue,
        _ => return None,
      }
    }
    None
  }

  /// SAFETY: `at` is null or the first entry of a list GetAdaptersAddresses filled in.
  unsafe fn read(mut at: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Adapter> {
    let mut out = Vec::new();
    while let Some(a) = unsafe { at.as_ref() } {
      let v4 = unsafe { a.Anonymous1.Anonymous.IfIndex };
      let index = if v4 != 0 { v4 } else { a.Ipv6IfIndex };
      out.push(Adapter {
        index,
        kind: a.IfType,
        driver: unsafe { text(a.Description) },
        hardware: is_hardware(index),
        online: a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null(),
      });
      at = a.Next;
    }
    out
  }

  /// SAFETY: null, or a string that ends in a zero.
  unsafe fn text(s: *const u16) -> String {
    if s.is_null() {
      return String::new();
    }
    let len = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, len) })
  }

  fn is_hardware(index: u32) -> bool {
    let mut row = MIB_IF_ROW2 {
      InterfaceIndex: index,
      ..Default::default()
    };
    // SAFETY: a whole row, with the number of the adapter asked about. The first flag is HardwareInterface.
    unsafe { GetIfEntry2(&mut row) == NO_ERROR && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 }
  }

  #[cfg(test)]
  mod tests {
    /// Whatever this machine's network is, asking works and only asks.
    #[test]
    fn this_machine_can_be_asked() {
      if let Some((way, adapters)) = super::look() {
        assert!(
          adapters.iter().any(|a| a.index == way),
          "the way goes through an adapter of the list"
        );
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const ETHERNET: u32 = 6;
  const WIFI: u32 = 71;
  const MOBILE: u32 = 243;

  fn adapter(index: u32, kind: u32, driver: &str, hardware: bool, online: bool) -> Adapter {
    Adapter {
      index,
      kind,
      driver: driver.into(),
      hardware,
      online,
    }
  }
  /// The PC's own Wi-Fi, number 1, and `other`, number 2.
  fn with_wifi(kind: u32, driver: &str, hardware: bool) -> Vec<Adapter> {
    vec![
      adapter(1, WIFI, "Example Wi-Fi 6 160MHz", true, true),
      adapter(2, kind, driver, hardware, false),
    ]
  }

  #[test]
  fn the_pcs_own_card_is_no_vpn_whatever_else_is_there() {
    let mut all = with_wifi(PROP_VIRTUAL, "WireGuard Tunnel", false);
    all.push(adapter(3, ETHERNET, "TAP-Windows Adapter V9", false, false));
    all.push(adapter(4, ETHERNET, "Hyper-V Virtual Ethernet Adapter", false, false));
    assert_eq!(answer(1, &all), Vpn::Off);
    for (kind, driver) in [
      (ETHERNET, "Example PCIe 2.5GbE Family Controller"),
      (WIFI, "Example Wireless-AC 9560"),
      (MOBILE, "Example Mobile Broadband Adapter"),
      (ETHERNET, "Remote NDIS based Internet Sharing Device"),
    ] {
      assert_eq!(answer(1, &[adapter(1, kind, driver, true, true)]), Vpn::Off, "{driver}");
    }
  }

  #[test]
  fn common_vpns_are_on() {
    for (kind, driver) in [
      (PROP_VIRTUAL, "WireGuard Tunnel"),
      (PROP_VIRTUAL, "Wintun Userspace Tunnel"),
      (PROP_VIRTUAL, "OpenVPN Data Channel Offload"),
      (PROP_VIRTUAL, "Some Tunnel Nobody Knows"),
      (TUNNEL, "Example Tunnel"),
      (PPP, "Work"),
      (ETHERNET, "TAP-Windows Adapter V9"),
      (ETHERNET, "SoftEther VPN Client Adapter - VPN"),
      (ETHERNET, "Cisco AnyConnect Virtual Miniport Adapter for Windows x64"),
      (ETHERNET, "PANGP Virtual Ethernet Adapter Secure"),
      (ETHERNET, "Fortinet Virtual Ethernet Adapter (NDIS 6.30)"),
      (ETHERNET, "ZeroTier Virtual Port"),
    ] {
      // Some of them pass for a real card.
      for hardware in [false, true] {
        assert_eq!(answer(2, &with_wifi(kind, driver, hardware)), Vpn::On, "{driver}");
      }
    }
  }

  /// Windows' own VPN, where the PC's connection itself is a software card: shared with virtual machines, or inside one.
  #[test]
  fn windows_own_vpn_over_a_shared_card_is_on() {
    for driver in [
      "Hyper-V Virtual Ethernet Adapter",
      "vmxnet3 VMware Ethernet Adapter",
      "Microsoft Network Adapter Multiplexor Driver",
    ] {
      let list = |online| {
        vec![
          adapter(1, ETHERNET, driver, false, online),
          adapter(2, PPP, "Work", false, false),
        ]
      };
      assert_eq!(answer(2, &list(true)), Vpn::On, "{driver}");
      assert_eq!(answer(2, &list(false)), Vpn::Unknown, "{driver}");
    }
  }

  #[test]
  fn software_adapters_of_virtual_machines_are_no_vpn() {
    for driver in [
      "Hyper-V Virtual Ethernet Adapter",
      "Hyper-V Virtual Ethernet Adapter #2",
      "VirtualBox Host-Only Ethernet Adapter",
      "VMware Virtual Ethernet Adapter for VMnet8",
      "Microsoft Network Adapter Multiplexor Driver",
      "Microsoft Wi-Fi Direct Virtual Adapter",
    ] {
      for kind in [ETHERNET, PROP_VIRTUAL] {
        assert_eq!(answer(2, &with_wifi(kind, driver, false)), Vpn::Off, "{driver}");
      }
    }
  }

  #[test]
  fn in_doubt_it_is_unknown() {
    // A software adapter nobody knows; Windows' own IPv6 tunnels; a number that is not in the list.
    assert_eq!(
      answer(2, &with_wifi(ETHERNET, "Example Virtual Adapter", false)),
      Vpn::Unknown
    );
    assert_eq!(
      answer(2, &with_wifi(TUNNEL, "Teredo Tunneling Pseudo-Interface", false)),
      Vpn::Unknown
    );
    assert_eq!(
      answer(2, &with_wifi(TUNNEL, "Microsoft IP-HTTPS Platform Interface", false)),
      Vpn::Unknown
    );
    assert_eq!(answer(9, &with_wifi(ETHERNET, "x", true)), Vpn::Unknown);
    assert_eq!(answer(1, &[]), Vpn::Unknown);
    // A PC that dials in by itself (PPPoE): its card is up but has no way to the internet of its own.
    let dialed = [
      adapter(1, ETHERNET, "Example GbE", true, false),
      adapter(2, PPP, "Broadband Connection", false, true),
    ];
    assert_eq!(answer(2, &dialed), Vpn::Unknown);
  }

  #[test]
  fn the_page_gets_one_word() {
    let words = [Vpn::On, Vpn::Off, Vpn::Unknown].map(|v| serde_json::to_string(&v).unwrap());
    assert_eq!(words, [r#""on""#, r#""off""#, r#""unknown""#]);
  }
}
