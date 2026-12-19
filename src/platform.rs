//! Only the interface class leaves this module in session metadata.

use crate::model::{Method, Sample};
use std::net::Ipv4Addr;

#[derive(Clone, Debug)]
pub struct Route {
    pub interface: String,
    pub gateway: Option<Ipv4Addr>,
}

#[cfg(windows)]
pub fn route(destination: Ipv4Addr) -> Route {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    let mut row = MIB_IPFORWARDROW::default();
    // SAFETY: IP Helper writes one initialized row into the caller's storage.
    if unsafe { GetBestRoute(u32::from_ne_bytes(destination.octets()), 0, &mut row) } != 0 {
        return Route {
            interface: "Indéterminée".into(),
            gateway: None,
        };
    }
    let mut iface = MIB_IFROW {
        dwIndex: row.dwForwardIfIndex,
        ..Default::default()
    };
    // SAFETY: dwIndex came from the route, and the output buffer is a full MIB_IFROW.
    let interface = if unsafe { GetIfEntry(&mut iface) } != 0 {
        "Indéterminée"
    } else {
        match iface.dwType {
            IF_TYPE_IEEE80211 => "Wi-Fi",
            IF_TYPE_ETHERNET_CSMACD => "Ethernet",
            _ => "Autre",
        }
    };
    Route {
        interface: interface.into(),
        gateway: (row.dwForwardNextHop != 0)
            .then(|| Ipv4Addr::from(row.dwForwardNextHop.to_ne_bytes())),
    }
}

#[cfg(not(windows))]
pub fn route(_: Ipv4Addr) -> Route {
    Route {
        interface: "Hors Windows".into(),
        gateway: None,
    }
}

#[cfg(windows)]
fn native_echo(ip: Ipv4Addr, ttl: Option<u8>, millis: u32, name: &str) -> Sample {
    use crate::model::Outcome;
    use windows_sys::Win32::{
        Foundation::{GetLastError, INVALID_HANDLE_VALUE},
        NetworkManagement::IpHelper::*,
    };
    let method = if ttl.is_some() {
        Method::Trace
    } else {
        Method::Icmp4
    };
    let data = *b"NetDoctor";
    let opts = IP_OPTION_INFORMATION {
        Ttl: ttl.unwrap_or(64),
        ..Default::default()
    };
    // Space for the reply, echoed payload and 8 extra ICMP error bytes.
    // Using a typed array gives the correct alignment on both 32 and 64 bit.
    let mut buffer = [ICMP_ECHO_REPLY::default(); 4];
    let addr = u32::from_ne_bytes(ip.octets());
    // SAFETY: synchronous API, live input buffers, no external pointers retained.
    // We inspect only scalar reply fields and release the valid handle once.
    let code = unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Sample::na(method, name, "ICMP indisponible");
        }
        let n = IcmpSendEcho(
            handle,
            addr,
            data.as_ptr().cast(),
            data.len() as u16,
            &opts,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            millis,
        );
        let status = if n == 0 {
            GetLastError()
        } else {
            buffer[0].Status
        };
        IcmpCloseHandle(handle);
        if n == 0 && status == 0 {
            return Sample::na(method, name, "Réponse invalide");
        }
        status
    };
    let ms = Some(buffer[0].RoundTripTime as f64);
    match code {
        0 if buffer[0].Address == addr => Sample::new(method, name, Outcome::Ok, ms, "Écho reçu"),
        IP_TTL_EXPIRED_TRANSIT if ttl.is_some() => {
            Sample::new(method, name, Outcome::Hop, ms, "Saut intermédiaire")
        }
        IP_REQ_TIMED_OUT => Sample::new(method, name, Outcome::Timeout, None, "Délai dépassé"),
        11002..=11005 | 11012..=11015 => {
            Sample::new(method, name, Outcome::Failed, None, &format!("ICMP {code}"))
        }
        _ => Sample::na(method, name, &format!("IP Helper {code}")),
    }
}

pub async fn echo(ip: Ipv4Addr, ttl: Option<u8>, millis: u32, name: &str) -> Sample {
    let method = if ttl.is_some() {
        Method::Trace
    } else {
        Method::Icmp4
    };
    #[cfg(windows)]
    let mut result = {
        let owned = name.to_owned();
        tokio::task::spawn_blocking(move || native_echo(ip, ttl, millis, &owned))
            .await
            .unwrap_or_else(|_| Sample::na(method, name, "IP Helper indisponible"))
    };
    #[cfg(not(windows))]
    let mut result = {
        let _ = (ip, millis);
        Sample::na(method, name, "Windows requis")
    };
    result.ttl = ttl;
    result
}

#[cfg(windows)]
pub fn enable_color() -> bool {
    use windows_sys::Win32::System::Console::*;
    let mut mode = 0;
    // SAFETY: use only the current stdout handle and an initialized DWORD.
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        GetConsoleMode(h, &mut mode) != 0
            && SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
pub fn enable_color() -> bool {
    true
}
