//! Earbuds that name no maker: a Device ID record of their chip's maker (an
//! SDK default shared by many brands), or none, and no service of a maker's
//! own. Several makers' earbuds look like that. While noise control would
//! otherwise start nothing, the makers whose earbuds may be these are tried
//! in turn ([`super::control::Pick::Probed`]): each sends one read that
//! changes nothing, and goes on only when the answer is one that only its
//! maker's firmware gives ([`super::control::Protocol::probe`]).
//!
//! Which makers are tried, and in which order, is [`PROBES`]: a maker is a
//! candidate only when the device's SDP records show what its earbuds list
//! ([`Probe::fits`]). A probe opens only a serial port record that SDP lists
//! and that is not a firmware update service ([`serial_places`]): never a
//! fixed channel, never an update service. A maker in [`SERVICE_PROBES`]
//! opens instead the service it names, when SDP lists it, and nothing else.

use std::time::Duration;

use bt_host::{BtHost, DeviceId, ID_SOURCE_BLUETOOTH, ID_SOURCE_USB, SdpRecord};

use super::Place;

/// Chip makers whose company id is the Device ID of many brands' earbuds:
/// such a record tells nothing of the brand
pub const CHIP_MAKERS: &[(u16, u16)] = &[
    // Qualcomm (CSR), Qualcomm
    (ID_SOURCE_BLUETOOTH, 0x000A),
    (ID_SOURCE_BLUETOOTH, 0x001D),
    (ID_SOURCE_BLUETOOTH, 0x00D7),
    // ISSC (Microchip)
    (ID_SOURCE_BLUETOOTH, 0x0039),
    // Realtek
    (ID_SOURCE_BLUETOOTH, 0x005D),
    // Airoha
    (ID_SOURCE_BLUETOOTH, 0x0094),
    (ID_SOURCE_BLUETOOTH, 0x07E3),
    // Bestechnic
    (ID_SOURCE_BLUETOOTH, 0x02B0),
    // Actions
    (ID_SOURCE_BLUETOOTH, 0x03E0),
    // Zhuhai Jieli
    (ID_SOURCE_BLUETOOTH, JIELI),
    // Bluetrum
    (ID_SOURCE_BLUETOOTH, 0x0642),
    // WuQi
    (ID_SOURCE_BLUETOOTH, 0x076E),
    // Nordic, by its USB vendor id
    (ID_SOURCE_USB, 0x1915),
];

const JIELI: u16 = 0x05D6;

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
/// A firmware update service's UUIDs start so (the SDK of Bestechnic's
/// chips, and others)
const UPDATE_SERVICE: &str = "66666666-";
/// A firmware update service's name starts so
const UPDATE_NAME: &str = "OTA";
/// The serial port record of Jieli's SDK is named so
const JIELI_SERIAL_NAME: &str = "JL_SPP";

/// A maker whose earbuds may be told by a probe
pub struct Probe {
    /// [`super::Vendor::id`]
    pub vendor: &'static str,
    /// Whether the device's SDP records show what that maker's earbuds list
    /// (beside a serial port record a probe may open, [`serial_places`])
    pub fits: fn(&[SdpRecord]) -> bool,
}

/// The makers tried, in this order. SoundPEATS and EarFun first: their read
/// is one Qualcomm's own protocol knows as a status read and leaves
/// unassigned, and both answer it, each with a model code of its own.
/// Moondrop's is a standard read of the same protocol (the model name).
/// UGREEN's and 1MORE's frames are their own: no other protocol known
/// takes them for a request, but nothing is known either of what other
/// firmware does with them, so they come last, 1MORE's (the least known)
/// after UGREEN's. Makers whose probe opens a control service instead of a
/// serial port ([`SERVICE_PROBES`]) come after those, and Jieli's own
/// protocol, which earbuds of many brands on its chips keep, after every
/// maker's.
pub const PROBES: &[Probe] = &[
    Probe { vendor: super::SOUNDPEATS, fits: any_serial_port },
    Probe { vendor: super::EARFUN, fits: any_serial_port },
    Probe { vendor: super::MOONDROP, fits: any_serial_port },
    // Jieli's Device ID, or its serial port record's name: the headphones
    // seen are on Jieli's chips
    Probe { vendor: super::UGREEN, fits: jieli },
    // A firmware update service beside the serial port: the earbuds seen are
    // on Bestechnic's chips
    Probe { vendor: super::ONEMORE, fits: update_service_beside },
    // A serial port on the channel every Baseus model seen uses, then on
    // Haylou's: their reads are their own frames, tried after all others
    Probe { vendor: super::BASEUS, fits: |r| serial_port_on(r, 1) },
    Probe { vendor: super::HAYLOU, fits: |r| serial_port_on(r, 10) },
    // Their control services, which other makers' devices may list too: each
    // probe looks there only ([`SERVICE_PROBES`])
    Probe { vendor: super::TECHNICS, fits: |r| lists_service_of(super::TECHNICS, r) },
    Probe { vendor: super::SHOKZ, fits: |r| lists_service_of(super::SHOKZ, r) },
    // The chip maker's own protocol, on the same signs as UGREEN's
    Probe { vendor: super::JIELI, fits: jieli },
];

/// Makers whose probe opens their control service (by its UUID in the SDP
/// records) instead of a serial port record: (vendor id, service)
const SERVICE_PROBES: &[(&str, &str)] =
    &[(super::TECHNICS, super::technics::SERVICE), (super::SHOKZ, super::shokz::SERVICE)];

/// The probe of a maker, if it has one
pub fn probe(vendor: &str) -> Option<&'static Probe> {
    PROBES.iter().find(|p| p.vendor == vendor)
}

/// No Device ID record, or a chip maker's
pub fn no_maker(d: Option<DeviceId>) -> bool {
    d.is_none_or(|d| CHIP_MAKERS.contains(&(d.source, d.vendor)))
}

/// The makers to probe on a device with these records, in the order tried:
/// none when its Device ID names a maker, or when a vendor claims the device
/// at the classic address `addr` by its Device ID, own service, vendor codec
/// or address block ([`super::Vendor::claim_with`]; `kept`: the vendor
/// remembered from an earlier connection), whatever that vendor's mode. Only makers
/// whose mode is Auto: developer mode's Never leaves them alone, and Always
/// tries them anyway.
pub fn candidates(
    addr: [u8; 6],
    records: &[SdpRecord],
    kept: Option<&str>,
    vendor_codec_ids: &[u32],
) -> Vec<&'static str> {
    candidates_in(addr, records, kept, vendor_codec_ids, super::mode)
}

/// [`candidates`], each maker's mode as `mode` gives it
fn candidates_in(
    addr: [u8; 6],
    records: &[SdpRecord],
    kept: Option<&str>,
    vendor_codec_ids: &[u32],
    mode: impl Fn(&str) -> super::Mode,
) -> Vec<&'static str> {
    let d = bt_host::device_id(records);
    if !no_maker(d) {
        return Vec::new();
    }
    let claimed = super::VENDORS
        .iter()
        .any(|v| v.claim_with(addr, d, v.lists_own_service(records), kept, vendor_codec_ids).theirs());
    if claimed {
        return Vec::new();
    }
    PROBES.iter().filter(|p| mode(p.vendor) == super::Mode::Auto && (p.fits)(records)).map(|p| p.vendor).collect()
}

/// Starts with `prefix`, case aside
fn starts(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

fn is_serial_port(r: &SdpRecord) -> bool {
    r.classes.iter().any(|c| c.eq_ignore_ascii_case(SERIAL_PORT))
}

fn is_update(r: &SdpRecord) -> bool {
    r.classes.iter().any(|c| starts(c, UPDATE_SERVICE)) || r.name.as_deref().is_some_and(|n| starts(n, UPDATE_NAME))
}

/// Where a probe looks: the RFCOMM channels of the serial port records that
/// are not a firmware update service, nor share the channel of one, in the
/// order listed
pub fn serial_places(records: &[SdpRecord]) -> Vec<Place> {
    let update: Vec<u8> = records.iter().filter(|r| is_update(r)).filter_map(|r| r.rfcomm_channel).collect();
    let mut channels: Vec<u8> = Vec::new();
    for r in records.iter().filter(|r| is_serial_port(r) && !is_update(r)) {
        if let Some(c) = r.rfcomm_channel.filter(|c| !update.contains(c) && !channels.contains(c)) {
            channels.push(c);
        }
    }
    channels.into_iter().map(Place::Channel).collect()
}

/// Where the probe of the maker `vendor` (an id) looks: its own service
/// when it is one of [`SERVICE_PROBES`] and the records list it, otherwise
/// [`serial_places`]
pub fn places_for(vendor: Option<&str>, records: &[SdpRecord]) -> Vec<Place> {
    match SERVICE_PROBES.iter().find(|&&(v, _)| Some(v) == vendor) {
        Some(&(_, service)) => {
            let listed =
                records.iter().any(|r| !is_update(r) && r.classes.iter().any(|c| c.eq_ignore_ascii_case(service)));
            if listed { vec![Place::Service(service)] } else { Vec::new() }
        }
        None => serial_places(records),
    }
}

/// The records list the control service the probe of `vendor` opens
fn lists_service_of(vendor: &str, records: &[SdpRecord]) -> bool {
    !places_for(Some(vendor), records).is_empty()
}

fn any_serial_port(records: &[SdpRecord]) -> bool {
    !serial_places(records).is_empty()
}

/// A serial port record a probe may open on `channel`
fn serial_port_on(records: &[SdpRecord], channel: u8) -> bool {
    serial_places(records).iter().any(|p| matches!(p, Place::Channel(c) if *c == channel))
}

fn jieli(records: &[SdpRecord]) -> bool {
    let id = bt_host::device_id(records).is_some_and(|d| (d.source, d.vendor) == (ID_SOURCE_BLUETOOTH, JIELI));
    let named = records.iter().any(|r| {
        is_serial_port(r)
            && !is_update(r)
            && r.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(JIELI_SERIAL_NAME))
    });
    any_serial_port(records) && (id || named)
}

fn update_service_beside(records: &[SdpRecord]) -> bool {
    any_serial_port(records) && records.iter().any(is_update)
}

/// The maker whose earbuds only their LE advertisement tells: it carries
/// their classic address ([`super::qcy`])
pub const ADVERTISED: &str = super::QCY;

/// Whether [`ADVERTISED`] is tried last for a device with these records,
/// after the makers claimed and probed ([`super::control::Pick::Advertised`]):
/// only while LE runs (`le`), when no Device ID names a maker (nor Jieli's:
/// that maker's models on Jieli's chips speak another protocol), no vendor
/// claims the device ([`candidates`]) and its mode is Auto
pub fn advertised(
    addr: [u8; 6],
    records: &[SdpRecord],
    kept: Option<&str>,
    vendor_codec_ids: &[u32],
    le: bool,
) -> Option<&'static str> {
    advertised_in(addr, records, kept, vendor_codec_ids, le, super::mode)
}

/// [`advertised`], the maker's mode as `mode` gives it
fn advertised_in(
    addr: [u8; 6],
    records: &[SdpRecord],
    kept: Option<&str>,
    vendor_codec_ids: &[u32],
    le: bool,
    mode: impl Fn(&str) -> super::Mode,
) -> Option<&'static str> {
    let d = bt_host::device_id(records);
    let jieli = d.is_some_and(|d| (d.source, d.vendor) == (ID_SOURCE_BLUETOOTH, JIELI));
    if !le || jieli || !no_maker(d) || mode(ADVERTISED) != super::Mode::Auto {
        return None;
    }
    let claimed = super::VENDORS
        .iter()
        .any(|v| v.claim_with(addr, d, v.lists_own_service(records), kept, vendor_codec_ids).theirs());
    (!claimed).then_some(ADVERTISED)
}

/// The pauses before the SDP records are asked for again while another
/// query runs
const RECORDS_RETRY: [Duration; 4] =
    [Duration::from_millis(250), Duration::from_millis(500), Duration::from_secs(1), Duration::from_secs(2)];

/// [`places_for`] the maker named `name` ([`super::Vendor::name`]) on the
/// device (none when its records are not known)
pub fn places(host: &BtHost, addr: [u8; 6], name: &str) -> Vec<Place> {
    let vendor = super::VENDORS.iter().find(|v| v.name == name).map(|v| v.id);
    let mut pauses = RECORDS_RETRY.iter();
    loop {
        match host.device_services(addr) {
            Ok(records) => return places_for(vendor, &records),
            Err(bt_host::ServicesError::Busy) => match pauses.next() {
                Some(&pause) => std::thread::sleep(pause),
                None => return Vec::new(),
            },
            Err(_) => return Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An address in no maker's block
    const A: [u8; 6] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];

    fn serial(channel: u8, name: Option<&str>) -> SdpRecord {
        SdpRecord {
            classes: vec![SERIAL_PORT.into()],
            name: name.map(str::to_owned),
            rfcomm_channel: Some(channel),
            ..Default::default()
        }
    }

    fn device_id(source: u16, vendor: u16, product: u16) -> SdpRecord {
        SdpRecord { device_id: Some(DeviceId { source, vendor, product }), ..Default::default() }
    }

    fn ota(channel: u8) -> SdpRecord {
        SdpRecord {
            classes: vec!["66666666-6666-6666-6666-666666666666".into()],
            name: Some("OTA1".into()),
            rfcomm_channel: Some(channel),
            ..Default::default()
        }
    }

    #[test]
    fn a_chip_makers_device_id_and_a_serial_port_make_candidates() {
        // Qualcomm's default record, as on many brands' earbuds: the makers
        // whose earbuds list only a serial port, in the order tried
        let qualcomm = [device_id(1, 0x000A, 0xFFFF), serial(11, None)];
        assert_eq!(
            candidates(A, &qualcomm, None, &[]),
            [super::super::SOUNDPEATS, super::super::EARFUN, super::super::MOONDROP]
        );
        // No Device ID at all: the same (Baseus too, on channel 1)
        assert_eq!(candidates(A, &[serial(11, None)], None, &[]).len(), 3);
        // Jieli's default record and its serial port's name: UGREEN too, and
        // the chip maker's own protocol last
        let jieli = [device_id(1, 0x05D6, 0x000A), serial(1, Some("JL_SPP"))];
        assert_eq!(candidates(A, &jieli, None, &[])[3], super::super::UGREEN);
        assert_eq!(candidates(A, &jieli, None, &[]).last(), Some(&super::super::JIELI));
        assert!(candidates(A, &[serial(1, Some("JL_SPP"))], None, &[]).contains(&super::super::UGREEN));
        // Bestechnic's update service beside the serial port: 1MORE too
        let bes = [device_id(1, 0x02B0, 0x0000), ota(13), serial(18, Some("Spp1"))];
        assert_eq!(candidates(A, &bes, None, &[]).last(), Some(&super::super::ONEMORE));
        assert!(!candidates(A, &bes, None, &[]).contains(&super::super::UGREEN));
    }

    #[test]
    fn baseus_and_haylou_after_every_other_maker() {
        use super::super::{BASEUS, EARFUN, HAYLOU, MOONDROP, ONEMORE, SOUNDPEATS, UGREEN};
        // A serial port on channel 1: Baseus last
        let qualcomm = [device_id(1, 0x000A, 0xFFFF), serial(1, None)];
        assert_eq!(candidates(A, &qualcomm, None, &[]), [SOUNDPEATS, EARFUN, MOONDROP, BASEUS]);
        // On channel 10: Haylou last
        assert_eq!(candidates(A, &[serial(10, None)], None, &[]), [SOUNDPEATS, EARFUN, MOONDROP, HAYLOU]);
        // Jieli's record on channel 1, and Bestechnic's update service beside
        // channel 10: after UGREEN and 1MORE
        let jieli = [device_id(1, 0x05D6, 0x000A), serial(1, Some("JL_SPP"))];
        assert_eq!(candidates(A, &jieli, None, &[])[3..], [UGREEN, BASEUS, super::super::JIELI]);
        let bes = [device_id(1, 0x02B0, 0x0000), ota(13), serial(10, Some("Spp1"))];
        assert_eq!(candidates(A, &bes, None, &[])[3..], [ONEMORE, HAYLOU]);
        // Neither on other channels, nor on the update service's
        assert!(
            !candidates(A, &[serial(11, None), serial(2, None)], None, &[])
                .iter()
                .any(|v| [BASEUS, HAYLOU].contains(v))
        );
        let mut update_on_1 = serial(1, Some("OTA"));
        update_on_1.classes.push("66666666-6666-6666-6666-666666666666".into());
        assert!(!candidates(A, &[update_on_1, ota(10), serial(10, None)], None, &[]).contains(&BASEUS));
        assert!(!candidates(A, &[ota(10), serial(10, None)], None, &[]).contains(&HAYLOU));
        // Their own company ids claim the earbuds: no probe at all
        for id in [0x0E66, 0x071F] {
            assert!(candidates(A, &[device_id(1, id, 1), serial(1, None), serial(10, None)], None, &[]).is_empty());
        }
        // Another maker's Device ID or own service: no probe either
        assert!(candidates(A, &[device_id(1, 0x0D72, 1), serial(1, None)], None, &[]).is_empty());
        let sony = SdpRecord { classes: vec![super::super::sony::SERVICE_V2.into()], ..Default::default() };
        assert!(candidates(A, &[sony, serial(1, None), serial(10, None)], None, &[]).is_empty());
        // In TOZO's address block: TOZO's
        assert!(candidates([0x94, 0x4B, 0xF8, 1, 2, 3], &[serial(1, None)], None, &[]).is_empty());
        // An earlier connection's Device ID kept
        assert!(candidates(A, &[serial(1, None)], Some(super::super::HUAWEI), &[]).is_empty());
    }

    #[test]
    fn a_makers_device_id_or_own_service_means_no_probe() {
        // EarFun's own company id: EarFun claims it, nothing is probed
        assert!(candidates(A, &[device_id(1, 0x0D72, 1), serial(11, None)], None, &[]).is_empty());
        // Another brand's id, even one without noise control here
        assert!(candidates(A, &[device_id(1, 0x0ECB, 1), serial(11, None)], None, &[]).is_empty());
        // Sony's own service over a chip maker's Device ID
        let sony = SdpRecord { classes: vec![super::super::sony::SERVICE_V2.into()], ..Default::default() };
        assert!(candidates(A, &[device_id(1, 0x0094, 1), sony, serial(1, None)], None, &[]).is_empty());
        // No Device ID now, Huawei's before (issue #842)
        assert!(candidates(A, &[serial(1, None)], Some(super::super::HUAWEI), &[]).is_empty());
        // No serial port record a probe may open: nothing
        assert!(candidates(A, &[device_id(1, 0x02B0, 0)], None, &[]).is_empty());
        assert!(candidates(A, &[ota(13)], None, &[]).is_empty());
    }

    #[test]
    fn a_vendor_codec_means_no_probe_whatever_its_makers_mode() {
        use super::super::{HUAWEI, Mode};
        let records = [serial(1, None)];
        for mode in [Mode::Auto, Mode::Never] {
            let modes = |id: &str| if id == HUAWEI { mode } else { Mode::Auto };
            assert!(candidates_in(A, &records, None, &[0x027D], modes).is_empty());
        }
    }

    #[test]
    fn an_address_block_means_no_probe_whatever_its_makers_mode() {
        use super::super::{Mode, TOZO};
        // In TOZO's block, with a chip maker's Device ID or none: TOZO's, as a
        // Device ID claim, even with TOZO left alone in developer mode
        let tozo_addr = [0x94, 0x4B, 0xF8, 1, 2, 3];
        let never_tozo = |id: &str| if id == TOZO { Mode::Never } else { Mode::Auto };
        for records in [vec![device_id(1, 0x000A, 0xFFFF), serial(11, None)], vec![serial(11, None)]] {
            assert!(candidates_in(tozo_addr, &records, None, &[], never_tozo).is_empty());
            assert!(candidates_in(tozo_addr, &records, None, &[], |_| Mode::Auto).is_empty());
            assert_eq!(candidates_in(A, &records, None, &[], never_tozo).len(), 3);
        }
    }

    #[test]
    fn never_and_always_take_a_maker_out_of_the_probes() {
        use super::super::{EARFUN, MOONDROP, Mode, SOUNDPEATS};
        let qualcomm = [device_id(1, 0x000A, 0xFFFF), serial(11, None)];
        let modes = |never: &'static str, always: &'static str| {
            move |id: &str| match id {
                _ if id == never => Mode::Never,
                _ if id == always => Mode::Always,
                _ => Mode::Auto,
            }
        };
        assert_eq!(candidates_in(A, &qualcomm, None, &[], modes(SOUNDPEATS, "")), [EARFUN, MOONDROP]);
        // Always: tried as developer mode says, not probed
        assert_eq!(candidates_in(A, &qualcomm, None, &[], modes(EARFUN, MOONDROP)), [SOUNDPEATS]);
    }

    fn fef0() -> SdpRecord {
        SdpRecord {
            classes: vec!["0000FEF0-0000-1000-8000-00805F9B34FB".into()],
            rfcomm_channel: Some(5),
            ..Default::default()
        }
    }

    #[test]
    fn the_shokz_service_only_adds_shokz() {
        use super::super::{Mode, SHOKZ, SOUNDPEATS, VENDORS};
        let probed = |ids: Vec<&'static str>, developer: bool| -> Vec<&'static str> {
            // As the stream filters them: untested makers in developer mode only
            ids.into_iter().filter(|id| developer || !super::super::vendor(id).unwrap().untested).collect()
        };
        // Devices that list it beside what they listed before: every claim
        // and every probe as before and in the same order, Shokz' added
        let chip = device_id(1, 0x000A, 0xFFFF);
        let sony = SdpRecord { classes: vec![super::super::sony::SERVICE_V2.into()], ..Default::default() };
        // (records, whether Shokz' probe is added): not where a Device ID
        // names a maker, nor where a maker claims the device
        for (before, added) in [
            (vec![chip.clone(), serial(11, None)], true),
            (vec![serial(1, None)], true),
            (vec![device_id(1, 0x02B0, 0), ota(13), serial(18, Some("Spp1"))], true),
            (vec![device_id(1, 0x05D6, 0x000A), serial(1, Some("JL_SPP"))], true),
            (vec![chip.clone()], true),
            (vec![device_id(1, 0x0D72, 1), serial(11, None)], false),
            (vec![device_id(1, 0x0094, 1), sony.clone(), serial(1, None)], false),
            (vec![device_id(1, 0x004C, 0x2014)], false),
        ] {
            let mut after = before.clone();
            after.push(fef0());
            let (was, now) = (candidates(A, &before, None, &[]), candidates(A, &after, None, &[]));
            let without = |ids: &[&'static str]| ids.iter().copied().filter(|&id| id != SHOKZ).collect::<Vec<_>>();
            assert_eq!(without(&now), was, "{before:?}");
            assert_eq!(now.contains(&SHOKZ), added, "{before:?}");
            // No vendor claims it by that service
            for v in VENDORS {
                let d = bt_host::device_id(&after);
                assert_eq!(
                    v.claim(d, v.lists_own_service(&after), false),
                    v.claim(d, v.lists_own_service(&before), false),
                    "{} {before:?}",
                    v.id
                );
            }
            // Developer mode off: nothing of it is probed, as before
            assert_eq!(probed(now.clone(), false), probed(was.clone(), false));
            // On: the other makers as before
            assert_eq!(without(&probed(now, true)), was);
        }
        // Shokz left alone: as before exactly
        let mut after = vec![chip, serial(11, None), fef0()];
        let never_shokz = |id: &str| if id == SHOKZ { Mode::Never } else { Mode::Auto };
        assert_eq!(candidates_in(A, &after, None, &[], never_shokz), candidates(A, &after[..2], None, &[]));
        // Its probe opens its own service, never a serial port
        assert!(
            matches!(places_for(Some(SHOKZ), &after)[..], [Place::Service(s)] if s == super::super::shokz::SERVICE)
        );
        assert!(matches!(places_for(Some(SOUNDPEATS), &after)[..], [Place::Channel(11)]));
        assert!(super::super::vendor(SOUNDPEATS).is_some());
        after.truncate(1);
        assert!(candidates(A, &after, None, &[]).is_empty());
    }

    #[test]
    fn a_probe_opens_only_serial_ports_that_are_no_update_service() {
        // 1MORE SonoFlow's records: the update service on 13, the serial
        // port on 18
        let sonoflow = [ota(13), serial(18, Some("Spp1"))];
        assert!(matches!(serial_places(&sonoflow)[..], [Place::Channel(18)]));
        // A serial port record that is the update service, or on its channel
        let mut update_serial = serial(5, Some("OTA"));
        update_serial.classes.push("66666666-6666-6666-6666-666666666666".into());
        assert!(serial_places(&[update_serial, serial(13, None), ota(13)]).is_empty());
        // Each channel once, in the order listed; records without a channel
        // or of another class are passed over
        let other = SdpRecord { classes: vec!["0000110b-0000-1000-8000-00805f9b34fb".into()], ..Default::default() };
        let no_channel = SdpRecord { classes: vec![SERIAL_PORT.into()], ..Default::default() };
        let places = serial_places(&[serial(12, None), other, no_channel, serial(1, None), serial(12, None)]);
        assert!(matches!(places[..], [Place::Channel(12), Place::Channel(1)]));
    }

    #[test]
    fn chip_makers_name_no_vendor() {
        for &(source, vendor) in CHIP_MAKERS {
            assert!(super::super::of(DeviceId { source, vendor, product: 0 }).is_none(), "{vendor:#06X}");
        }
        assert!(no_maker(None));
        assert!(!no_maker(Some(DeviceId { source: 1, vendor: 0x0D72, product: 0 })));
        // Each maker probed has a noise control, and no Device ID or service
        // that names it so far (EarFun's company id is assumed, not seen)
        for p in PROBES {
            let v = super::super::vendor(p.vendor).unwrap();
            assert!(v.control.is_some() && v.untested && v.services.is_empty(), "{}", p.vendor);
        }
    }

    #[test]
    fn the_maker_found_by_its_advert_only_where_nothing_else_tells() {
        use super::super::{Mode, QCY};
        let auto = |_: &str| Mode::Auto;
        // A chip maker's Device ID or none, LE running: tried last
        for records in [vec![device_id(1, 0x000A, 0xFFFF)], vec![], vec![device_id(1, 0x02B0, 0), ota(13)]] {
            assert_eq!(advertised_in(A, &records, None, &[], true, auto), Some(QCY));
            // No LE: no scan
            assert_eq!(advertised_in(A, &records, None, &[], false, auto), None);
        }
        // A maker's Device ID, its own service, its address block, the
        // Device ID an earlier connection gave: never
        assert_eq!(advertised_in(A, &[device_id(1, 0x0D72, 1)], None, &[], true, auto), None);
        assert_eq!(advertised_in(A, &[device_id(1, 0x0ECB, 1)], None, &[], true, auto), None);
        let sony = SdpRecord { classes: vec![super::super::sony::SERVICE_V2.into()], ..Default::default() };
        assert_eq!(advertised_in(A, &[device_id(1, 0x0094, 1), sony], None, &[], true, auto), None);
        assert_eq!(advertised_in([0x94, 0x4B, 0xF8, 1, 2, 3], &[], None, &[], true, auto), None);
        assert_eq!(advertised_in(A, &[], Some(super::super::HUAWEI), &[], true, auto), None);
        // Huawei's own codec listed
        assert_eq!(advertised_in(A, &[], None, &[0x027D], true, auto), None);
        // Jieli's Device ID: that maker's models there speak another protocol
        assert_eq!(
            advertised_in(A, &[device_id(1, 0x05D6, 0x000A), serial(1, Some("JL_SPP"))], None, &[], true, auto),
            None
        );
        // Never, or Always (tried as developer mode says): not as a last resort
        for mode in [Mode::Never, Mode::Always] {
            assert_eq!(
                advertised_in(A, &[], None, &[], true, |id: &str| if id == QCY { mode } else { Mode::Auto }),
                None
            );
        }
        assert!(super::super::vendor(ADVERTISED).unwrap().control.is_some());
    }

    /// The record of Technics' chip maker's control service
    fn airoha(channel: u8) -> SdpRecord {
        SdpRecord {
            classes: vec![super::super::technics::SERVICE.to_uppercase()],
            rfcomm_channel: Some(channel),
            ..Default::default()
        }
    }

    #[test]
    fn technics_is_probed_on_its_chip_makers_service_only() {
        use super::super::{EARFUN, MOONDROP, SOUNDPEATS, TECHNICS};
        let chip = device_id(1, 0x0094, 0x0004);
        // The service with the chip maker's Device ID, or none: Technics
        assert_eq!(candidates(A, &[chip.clone(), airoha(21)], None, &[]), [TECHNICS]);
        assert_eq!(candidates(A, &[airoha(21)], None, &[]), [TECHNICS]);
        // Beside a serial port: after the makers found there
        assert_eq!(
            candidates(A, &[chip.clone(), serial(2, None), airoha(21)], None, &[]),
            [SOUNDPEATS, EARFUN, MOONDROP, TECHNICS]
        );
        // Without the service: never Technics
        assert!(!candidates(A, &[chip.clone(), serial(2, None)], None, &[]).contains(&TECHNICS));
        // The service as a firmware update record: not opened
        let mut update = airoha(21);
        update.name = Some("OTA".into());
        assert!(candidates(A, &[chip.clone(), update], None, &[]).is_empty());
    }

    #[test]
    fn technics_is_not_probed_when_a_maker_claims_the_earbuds() {
        use super::super::{Mode, TECHNICS};
        let airoha_records = |id: SdpRecord| vec![id, airoha(21), serial(2, None)];
        // Panasonic's company id: claimed by Technics itself, not probed
        assert!(candidates(A, &airoha_records(device_id(1, 0x003A, 1)), None, &[]).is_empty());
        // Another brand's id, another maker's own service, an earlier
        // connection's Device ID
        assert!(candidates(A, &airoha_records(device_id(1, 0x0ECB, 1)), None, &[]).is_empty());
        let sony = SdpRecord { classes: vec![super::super::sony::SERVICE_V2.into()], ..Default::default() };
        assert!(candidates(A, &[device_id(1, 0x0094, 4), sony, airoha(21)], None, &[]).is_empty());
        assert!(candidates(A, &[airoha(21)], Some(super::super::HUAWEI), &[]).is_empty());
        // Developer mode's Never or Always: not probed
        for mode in [Mode::Never, Mode::Always] {
            let m = move |id: &str| if id == TECHNICS { mode } else { Mode::Auto };
            assert!(candidates_in(A, &[airoha(21)], None, &[], m).is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn a_service_probe_opens_its_service_and_nothing_else() {
        use super::super::{SOUNDPEATS, TECHNICS};
        let records = [serial(2, None), airoha(21), ota(13)];
        // Technics: the service, by its UUID, never a serial port
        let places = places_for(Some(TECHNICS), &records);
        assert!(matches!(places[..], [Place::Service(s)] if s == super::super::technics::SERVICE));
        assert!(places_for(Some(TECHNICS), &[serial(2, None)]).is_empty());
        // Serial port makers: their serial ports, never the service
        assert!(matches!(places_for(Some(SOUNDPEATS), &records)[..], [Place::Channel(2)]));
        assert!(matches!(places_for(None, &records)[..], [Place::Channel(2)]));
        // The probe of every maker that names a service is its own
        for &(vendor, service) in SERVICE_PROBES {
            assert!(probe(vendor).is_some(), "{vendor}");
            assert!(service.chars().all(|c| !c.is_ascii_uppercase()), "{vendor}");
        }
    }
}
