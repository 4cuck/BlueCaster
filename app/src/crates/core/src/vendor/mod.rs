//! What single vendors' devices need beyond the standard profiles, one module
//! per vendor: `channel` is the RFCOMM control channel some of them share.
//!
//! [`VENDORS`] lists them for the rest of the app: how their earbuds are
//! told apart (by the maker's id in their Device ID record, never by their
//! name: the user may choose that), and the options developer mode offers
//! for each. Developer
//! mode's overrides ([`set_overrides`]) are kept by vendor id, so a vendor
//! added here needs nothing more in the settings or the UI than the labels
//! of its options (issue #237).
//!
//! A maker whose app hides a codec behind a setting adds a [`CodecSwitch`]:
//! its module and its entry here are all it needs, the stream asks for the
//! codec through it ([`crate::stream`]). [`APP_HINTS`] lists the makers whose
//! app may hide a codec, for the hint shown when one falls back.
//!
//! A maker whose earbuds have noise control over their own control service
//! adds a [`control::Control`]: the stream keeps that channel open while it
//! runs, and Home, the tray and the shortcut keys set the mode through it.

pub mod apple;
pub mod audio_technica;
pub mod baseus;
pub mod bose;
pub mod bowers_wilkins;
pub mod cambridge;
mod channel;
pub mod control;
pub mod earfun;
pub mod edifier;
pub mod fiio;
pub mod gatt;
pub mod haylou;
pub mod huawei;
pub mod jabra;
pub mod jbl;
pub mod jieli;
pub mod moondrop;
pub mod nothing;
pub mod onemore;
pub mod oppo;
pub mod pixelbuds;
pub mod probe;
pub mod qcy;
pub mod realme;
pub mod safer;
pub mod samsung;
pub mod sennheiser;
pub mod shokz;
pub mod sony;
pub mod soundcore;
pub mod soundpeats;
pub mod technics;
pub mod tozo;
pub mod ugreen;
pub mod vivo;
pub mod xiaomi;

use std::collections::BTreeMap;
use std::sync::RwLock;

use bt_host::{BtHost, DeviceId, ID_SOURCE_BLUETOOTH, ID_SOURCE_USB};
use codec::CodecKind;
use serde::{Deserialize, Serialize};

pub use channel::Place;

/// What a maker's codec switch did ([`CodecSwitch::ask`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Nothing written: no control channel, no answer, no such setting, or
    /// the headphones did not take it
    Nothing,
    /// The setting was as wanted already
    AlreadySet,
    /// Written; the value it had, for [`CodecSwitch::set_back`]. A new
    /// connection is due (the headphones may restart for it).
    Written(u32),
}

/// A setting in the headphones that makes them offer codecs, as the maker's
/// app sets it
pub struct CodecSwitch {
    /// The codecs it makes them offer
    pub codecs: &'static [CodecKind],
    /// Reads the setting and, unless it is as wanted already, writes it
    pub ask: fn(&BtHost, [u8; 6], CodecKind) -> Asked,
    /// Writes back the value [`Asked::Written`] gave. True when written: a
    /// new connection is due.
    pub set_back: fn(&BtHost, [u8; 6], u32) -> bool,
}

/// A vendor whose earbuds BlueCaster speaks to over their own protocol
pub struct Vendor {
    /// Key of its overrides (settings, IPC)
    pub id: &'static str,
    /// Shown, and in the log
    pub name: &'static str,
    /// Its makers' ids in a Device ID record: (source, vendor id)
    pub ids: &'static [(u16, u16)],
    /// Service classes only its earbuds list (128-bit, lowercase): they
    /// tell them apart when there is no Device ID record. One ending in `*`
    /// is a prefix: the rest differs per model.
    pub services: &'static [&'static str],
    /// Its own service counts also when a Device ID record names another
    /// maker: earbuds whose record gives their chip's maker (vivo TWS 5 Pro:
    /// Bestechnic, issue #814; Sony, Nothing and Soundcore earbuds may do the
    /// same). See [`Vendor::claim`].
    pub service_over_device_id: bool,
    /// Developer mode's switches of its own (ids; the UI labels them)
    pub options: &'static [&'static str],
    /// Its setting that makes the headphones offer a codec, asked for by
    /// any stream that wants one of its codecs
    pub switch: Option<CodecSwitch>,
    /// Its earbuds' noise control (and batteries), kept open while a stream
    /// to them runs
    pub control: Option<control::Control>,
    /// Its protocol was not tried with real headphones: used only while
    /// developer mode is on
    pub untested: bool,
}

/// Vendors whose other features were tried with real headphones, but not
/// their control session ([`Vendor::control`]): it runs only while
/// developer mode is on ([`Vendor::control_in`])
const UNTESTED_CONTROL: &[&str] = &[HUAWEI, OPPO, VIVO];

pub const OPPO: &str = "oppo";
pub const APPLE: &str = "apple";
pub const HUAWEI: &str = "huawei";
pub const VIVO: &str = "vivo";
pub const SONY: &str = "sony";
pub const NOTHING: &str = "nothing";
pub const SOUNDCORE: &str = "soundcore";
pub const EARFUN: &str = "earfun";
pub const TECHNICS: &str = "technics";
pub const EDIFIER: &str = "edifier";
pub const AUDIO_TECHNICA: &str = "audio_technica";
pub const UGREEN: &str = "ugreen";
pub const FIIO: &str = "fiio";
pub const CAMBRIDGE_AUDIO: &str = "cambridge_audio";
pub const SOUNDPEATS: &str = "soundpeats";
pub const QCY: &str = "qcy";
pub const MOONDROP: &str = "moondrop";
pub const REALME: &str = "realme";
pub const SAMSUNG: &str = "samsung";
pub const ONEMORE: &str = "onemore";
pub const BOSE: &str = "bose";
pub const SENNHEISER: &str = "sennheiser";
pub const GOOGLE: &str = "google";
pub const TOZO: &str = "tozo";
pub const JABRA: &str = "jabra";
pub const JIELI: &str = "jieli";
pub const BASEUS: &str = "baseus";
pub const HAYLOU: &str = "haylou";
pub const SHOKZ: &str = "shokz";
pub const JBL: &str = "jbl";
pub const BOWERS_WILKINS: &str = "bowers_wilkins";
pub const XIAOMI: &str = "xiaomi";
/// OPPO: asked for Hi-Res on every connection, the record notwithstanding
pub const OPPO_EVERY_CONNECTION: &str = "every_connection";
/// vivo: LE Audio looked for on every connection, the record notwithstanding
pub const VIVO_EVERY_CONNECTION: &str = "every_connection";

pub const VENDORS: &[Vendor] = &[
    // Apple
    Vendor {
        id: APPLE,
        name: "AirPods",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x004C), (ID_SOURCE_USB, 0x05AC)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: None,
        untested: false,
    },
    // Huawei, and Honor (the same protocol)
    Vendor {
        id: HUAWEI,
        name: "Huawei",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x027D), (ID_SOURCE_BLUETOOTH, 0x09C6), (ID_SOURCE_USB, 0x12D1)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(huawei::CONTROL),
        untested: false,
    },
    Vendor {
        id: OPPO,
        name: "OPPO",
        // OPPO and OnePlus (the same app, HeyMelody, and the same service)
        ids: &[
            (ID_SOURCE_BLUETOOTH, 0x079A),
            (ID_SOURCE_BLUETOOTH, 0x072F),
            (ID_SOURCE_USB, 0x22D9),
            (ID_SOURCE_USB, 0x2A70),
        ],
        // HeyMelody's own service, named after OPPO's company id: OnePlus
        // Buds 4 list it and no Device ID record (issue #663)
        services: &[oppo::OWN_SERVICE],
        service_over_device_id: false,
        options: &[OPPO_EVERY_CONNECTION],
        switch: None,
        control: Some(realme::OPPO_CONTROL),
        untested: false,
    },
    // vivo, and iQOO (the same protocol)
    Vendor {
        id: VIVO,
        name: "vivo",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0837)],
        // The service of vivo's protocol, named after vivo's company id;
        // the TWS 5 Pro's Device ID names Bestechnic (issue #814)
        services: &[vivo::OWN_SERVICE],
        service_over_device_id: true,
        options: &[VIVO_EVERY_CONNECTION],
        switch: None,
        control: Some(vivo::CONTROL),
        untested: false,
    },
    // Sony: LDAC with the connection mode that favours sound quality. Their
    // Device ID record may name the chip's maker instead; their control
    // services are their own.
    Vendor {
        id: SONY,
        name: "Sony",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x012D), (ID_SOURCE_USB, 0x054C)],
        services: &[sony::SERVICE_V2, sony::SERVICE_V1],
        service_over_device_id: true,
        options: &[],
        switch: Some(sony::SWITCH),
        control: Some(sony::CONTROL),
        untested: true,
    },
    // Nothing, and CMF: LDAC or LHDC V5 with the app's hi-res codec setting
    Vendor {
        id: NOTHING,
        name: "Nothing",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0CCB)],
        services: &[nothing::SERVICE],
        service_over_device_id: true,
        options: &[],
        switch: Some(nothing::SWITCH),
        control: Some(nothing::CONTROL),
        untested: true,
    },
    // Anker's Soundcore: LDAC turned on as in their app. The service's last
    // digits differ per model.
    Vendor {
        id: SOUNDCORE,
        name: "Soundcore",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0CC2)],
        services: &[soundcore::SERVICES],
        service_over_device_id: true,
        options: &[],
        switch: Some(soundcore::SWITCH),
        control: Some(soundcore::CONTROL),
        untested: true,
    },
    // EarFun: LDAC or the aptX family, as their codec setting chooses. Their
    // Device ID record may name the chip's maker instead; their control
    // service is the common serial port one.
    Vendor {
        id: EARFUN,
        name: "EarFun",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0D72)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(earfun::SWITCH),
        control: Some(earfun::CONTROL),
        untested: true,
    },
    // Panasonic's Technics: LDAC with the connection mode that includes it,
    // and noise control. Their control service is their chip maker's, shared
    // with other makers; the model the earbuds report decides whether
    // anything more is sent.
    Vendor {
        id: TECHNICS,
        name: "Technics",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x003A), (ID_SOURCE_USB, 0x04DA)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(technics::SWITCH),
        control: Some(technics::CONTROL),
        untested: true,
    },
    // Edifier: LDAC turned on as in their app. Their control service is their
    // own.
    Vendor {
        id: EDIFIER,
        name: "Edifier",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x07E0)],
        services: &[edifier::SERVICE],
        service_over_device_id: true,
        options: &[],
        switch: Some(edifier::SWITCH),
        control: Some(edifier::CONTROL),
        untested: true,
    },
    // Audio-Technica: LDAC with the app's codec preference, the battery and
    // multipoint (models on a Realtek chip). Their control service is
    // Realtek's or the common serial port one.
    Vendor {
        id: AUDIO_TECHNICA,
        name: "Audio-Technica",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0618), (ID_SOURCE_USB, 0x0909)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(audio_technica::SWITCH),
        control: Some(audio_technica::CONTROL),
        untested: true,
    },
    // UGREEN: LDAC with the app's Hi-Res setting. Their control service is
    // the common serial port one.
    Vendor {
        id: UGREEN,
        name: "UGREEN",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0FA6)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(ugreen::SWITCH),
        control: Some(ugreen::CONTROL),
        untested: true,
    },
    // FiiO's receivers: the codec list of their app, which turns off every
    // codec not on it. Their control service is their chip maker's; the
    // device type the receiver reports decides whether it is written.
    Vendor {
        id: FIIO,
        name: "FiiO",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x04A5), (ID_SOURCE_USB, 0x2972)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(fiio::SWITCH),
        control: None,
        untested: true,
    },
    // Cambridge Audio: LDAC added to the earbuds' codec list as in their app
    // (LDAC turns multipoint off). Their control service is the common
    // serial port one; a well-formed answer under their own GAIA vendor id
    // decides.
    Vendor {
        id: CAMBRIDGE_AUDIO,
        name: "Cambridge Audio",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0B9E), (ID_SOURCE_USB, 0x22E8)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(cambridge::SWITCH),
        control: None,
        untested: true,
    },
    // Samsung's Galaxy Buds: noise control and batteries. Their own Device
    // ID; the Buds2 and later list Samsung's own services too.
    Vendor {
        id: SAMSUNG,
        name: "Samsung",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0075)],
        services: &[samsung::SERVICE, samsung::MODEL_SERVICES],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(samsung::CONTROL),
        untested: true,
    },
    // Bose: noise control and the battery. Their control service is the
    // common serial port one.
    Vendor {
        id: BOSE,
        name: "Bose",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x009E), (ID_SOURCE_USB, 0x05A7)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(bose::CONTROL),
        untested: true,
    },
    // Sennheiser: noise control, the battery, the equalizer and multipoint,
    // over their own control service. Their Device ID record may name the chip's maker instead; the
    // protocol takes only frames under Sennheiser's own vendor id.
    Vendor {
        id: SENNHEISER,
        name: "Sennheiser",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0494), (ID_SOURCE_USB, 0x1377)],
        services: &[sennheiser::SERVICE],
        service_over_device_id: true,
        options: &[],
        switch: None,
        control: Some(sennheiser::CONTROL),
        untested: true,
    },
    // Google's Pixel Buds: noise control and batteries over their own
    // control service
    Vendor {
        id: GOOGLE,
        name: "Pixel Buds",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x00E0)],
        services: &[pixelbuds::SERVICE],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(pixelbuds::CONTROL),
        untested: true,
    },
    // No Device ID and no service of their own known for these: developer
    // mode's "Always" uses them, and some are probed ([`probe`]); what the
    // device answers decides whether it is theirs.
    // SoundPEATS: LDAC with the app's LDAC setting, over the serial port
    // service; the firmware string the earbuds report must have their shape
    Vendor {
        id: SOUNDPEATS,
        name: "SoundPEATS",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(soundpeats::SWITCH),
        control: Some(soundpeats::CONTROL),
        untested: true,
    },
    // QCY: LDAC with the app's LDAC setting, noise control, batteries and
    // the custom equalizer, over Bluetooth LE; found by their advert, which
    // carries the classic address
    Vendor {
        id: QCY,
        name: "QCY",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(qcy::SWITCH),
        control: Some(qcy::CONTROL),
        untested: true,
    },
    // Moondrop: LDAC with the app's codec setting; their feature list must
    // have Moondrop's codec feature
    Vendor {
        id: MOONDROP,
        name: "Moondrop",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: Some(moondrop::SWITCH),
        control: Some(moondrop::CONTROL),
        untested: true,
    },
    // realme: noise control over OPPO's protocol. Their Device ID record
    // names the chip's maker; some list realme's own service, most only
    // OPPO's, as OPPO's and OnePlus' earbuds do too: the product id the
    // earbuds report decides what is offered (realme.rs). Earbuds whose
    // Device ID is OPPO's stay OPPO's alone (Vendor::claim); OPPO's Hi-Res
    // switch goes by its own claim in any case.
    Vendor {
        id: REALME,
        name: "realme",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x08A4)],
        services: &[realme::SERVICE, oppo::OWN_SERVICE],
        service_over_device_id: true,
        options: &[],
        switch: None,
        control: Some(realme::CONTROL),
        untested: true,
    },
    // Xiaomi, Redmi and POCO: the batteries, noise control, low latency and
    // multipoint over Xiaomi's own service, after the login most models ask
    // for. Their Device ID record names the chip's maker: the service decides.
    Vendor {
        id: XIAOMI,
        name: xiaomi::NAME,
        ids: &[(ID_SOURCE_BLUETOOTH, 0x038F), (ID_SOURCE_USB, 0x2717)],
        services: &[xiaomi::SERVICE],
        service_over_device_id: true,
        options: &[],
        switch: None,
        control: Some(xiaomi::CONTROL),
        untested: true,
    },
    // 1MORE SonoFlow: noise control over the serial port service; a read
    // answer in their format decides
    Vendor {
        id: ONEMORE,
        name: "1MORE",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(onemore::CONTROL),
        untested: true,
    },
    // TOZO: noise control over their GATT service (earbuds) or a serial
    // port channel (headphones); found by their address blocks
    Vendor {
        id: TOZO,
        name: "TOZO",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(tozo::CONTROL),
        untested: true,
    },
    // Jabra (GN): noise control, the equalizer and the battery over the
    // common serial port service; the headset must answer in Jabra's format
    Vendor {
        id: JABRA,
        name: "Jabra",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0067)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(jabra::CONTROL),
        untested: true,
    },
    // Earbuds on Jieli's chips with the chip maker's own control protocol,
    // whatever their brand: probed after the makers above ([`probe`]); only
    // a valid answer in that protocol decides
    Vendor {
        id: JIELI,
        name: jieli::NAME,
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(jieli::CONTROL),
        untested: true,
    },
    // Baseus: batteries and noise control over the serial port service; no
    // Device ID record of theirs seen yet, their answer to a battery read
    // decides (probed)
    Vendor {
        id: BASEUS,
        name: "Baseus",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0E66)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(baseus::CONTROL),
        untested: true,
    },
    // Haylou (Dongguan Liesheng): the battery and noise control over their
    // control channel; no Device ID record of theirs seen yet, their answer
    // to a battery read decides (probed)
    Vendor {
        id: HAYLOU,
        name: "Haylou",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x071F)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(haylou::CONTROL),
        untested: true,
    },
    // Shokz: the battery, the equalizer and multipoint over their own
    // control service. Their Device ID record names their chip's maker, and
    // other makers' devices may list the same service: it only makes them
    // a candidate for a probe ([`probe`]), and the headphones' answer in
    // Shokz' format decides.
    Vendor {
        id: SHOKZ,
        name: "Shokz",
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0CAC)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(shokz::CONTROL),
        untested: true,
    },
    // JBL (Harman): the battery, noise control and the equalizer of the
    // models their app reaches over Bluetooth LE; the model the headphones
    // report decides
    Vendor {
        id: JBL,
        name: "JBL",
        ids: &[(ID_SOURCE_BLUETOOTH, jbl::COMPANY)],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(jbl::CONTROL),
        untested: true,
    },
    // Bowers & Wilkins: the battery, noise control and the equalizer over
    // Bluetooth LE, at an address of the headphones' own; found by their
    // advert, and checked against the classic address they report
    Vendor {
        id: BOWERS_WILKINS,
        name: "Bowers & Wilkins",
        ids: &[],
        services: &[],
        service_over_device_id: false,
        options: &[],
        switch: None,
        control: Some(bowers_wilkins::CONTROL),
        untested: true,
    },
];

/// A maker whose app may hide codecs behind a setting, or turn them off
/// while the headphones are connected to two devices: the hint when one of
/// them falls back ([`app_hint_for`]). By the maker's id in the Device ID
/// record, or by a service only that maker's headphones list
/// ([`HINT_SERVICES`]): headphones that give their chip's maker and list
/// no such service get no hint.
pub struct AppHint {
    /// (source, vendor id) as in [`Vendor::ids`]
    pub ids: &'static [(u16, u16)],
    /// The maker's name, as the hint says "the ... app"
    pub app: &'static str,
    pub codecs: &'static [CodecKind],
}

/// Huawei and OPPO are left out: BlueCaster sets their modes itself
pub const APP_HINTS: &[AppHint] = &[
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x012D), (ID_SOURCE_USB, 0x054C)], app: "Sony", codecs: &[CodecKind::Ldac] },
    // Anker
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x0CC2)], app: "Soundcore", codecs: &[CodecKind::Ldac] },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x0CCB)], app: "Nothing", codecs: &[CodecKind::Ldac, CodecKind::LhdcV5] },
    AppHint {
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0D72)],
        app: "EarFun",
        codecs: &[CodecKind::Ldac, CodecKind::Aptx, CodecKind::AptxHd, CodecKind::AptxLl, CodecKind::AptxAdaptive],
    },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x038F)], app: "Xiaomi", codecs: &[CodecKind::Ldac, CodecKind::LhdcV5] },
    // Panasonic: LDAC is off until turned on in Technics' app, and may be
    // off while connected to two devices
    AppHint {
        ids: &[(ID_SOURCE_BLUETOOTH, 0x003A), (ID_SOURCE_USB, 0x04DA)],
        app: "Technics",
        codecs: &[CodecKind::Ldac],
    },
    // The codec is chosen in the app
    AppHint {
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0618), (ID_SOURCE_USB, 0x0909)],
        app: "Audio-Technica",
        codecs: &[CodecKind::Ldac, CodecKind::Aptx, CodecKind::AptxHd, CodecKind::AptxAdaptive],
    },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x07E0)], app: "Edifier", codecs: &[CodecKind::Ldac, CodecKind::LhdcV5] },
    // Audio Partnership: no LDAC while connected to two devices
    AppHint {
        ids: &[(ID_SOURCE_BLUETOOTH, 0x0B9E), (ID_SOURCE_USB, 0x22E8)],
        app: "Cambridge Audio",
        codecs: &[CodecKind::Ldac],
    },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x0FA6)], app: "UGREEN", codecs: &[CodecKind::Ldac] },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x0E66)], app: "Baseus", codecs: &[CodecKind::Ldac] },
    AppHint { ids: &[(ID_SOURCE_BLUETOOTH, 0x08A4)], app: "realme", codecs: &[CodecKind::Ldac, CodecKind::LhdcV5] },
    // Its receivers turn off each codec not chosen in its app
    AppHint {
        ids: &[(ID_SOURCE_BLUETOOTH, 0x04A5), (ID_SOURCE_USB, 0x2972)],
        app: "FiiO Control",
        codecs: &[
            CodecKind::Ldac,
            CodecKind::Aptx,
            CodecKind::AptxHd,
            CodecKind::AptxLl,
            CodecKind::AptxAdaptive,
            CodecKind::LhdcV5,
        ],
    },
];

/// The maker whose app may hide `codec` on headphones of this Device ID
pub fn app_hint(d: DeviceId, codec: CodecKind) -> Option<&'static str> {
    APP_HINTS.iter().find(|h| h.ids.contains(&(d.source, d.vendor)) && h.codecs.contains(&codec)).map(|h| h.app)
}

/// Services only one maker's headphones list, with the [`AppHint::app`]
/// they stand for. Many earbuds give their chip maker's default Device ID
/// record (Bestechnic's on Nothing, Soundcore, realme and Redmi earbuds), so
/// their own service is what tells their maker. Ending in `*`: a prefix.
pub const HINT_SERVICES: &[(&str, &str)] = &[
    (sony::SERVICE_V2, "Sony"),
    (sony::SERVICE_V1, "Sony"),
    (nothing::SERVICE, "Nothing"),
    (soundcore::SERVICES, "Soundcore"),
    (edifier::SERVICE, "Edifier"),
    // Xiaomi's member service (0xFD2D), and its older one
    ("0000fd2d-0000-1000-8000-00805f9b34fb", "Xiaomi"),
    ("00001101-0000-1000-8000-008584d01810", "Xiaomi"),
    // realme's company id as a 16-bit service
    ("000008a4-0000-1000-8000-00805f9b34fb", "realme"),
];

/// The maker whose app may hide `codec` on headphones with these SDP
/// records: by their Device ID, else by a service only that maker's
/// headphones list ([`HINT_SERVICES`])
pub fn app_hint_for(records: &[bt_host::SdpRecord], codec: CodecKind) -> Option<&'static str> {
    if let Some(app) = bt_host::device_id(records).and_then(|d| app_hint(d, codec)) {
        return Some(app);
    }
    let listed = |service: &str| records.iter().flat_map(|r| &r.classes).any(|c| service_matches(service, c));
    HINT_SERVICES
        .iter()
        .filter(|(service, _)| listed(service))
        .map(|&(_, app)| app)
        .find(|&app| APP_HINTS.iter().any(|h| h.app == app && h.codecs.contains(&codec)))
}

/// Services that tell a maker and that no vendor here lists as its own
/// ([`Vendor::services`], [`HINT_SERVICES`]): only for the log
/// ([`makers_by_service`]). 16-bit ones are the maker's member service
/// (Bluetooth SIG).
const MAKER_SERVICES: &[(&str, &str)] = &[
    // Huawei's member service, on FreeBuds Pro 4
    ("0000fd9a-0000-1000-8000-00805f9b34fb", "Huawei"),
    // Bose's, on QC Earbuds II and QC Ultra Earbuds
    ("346d5c4b-00c2-4e4c-a679-fd02f02aa148", "Bose"),
    ("77265d41-a3ee-4391-8cb3-9c63521da246", "Bose"),
    ("88b0ee3c-3c66-492c-bd06-835676f316fe", "Bose"),
];

/// The makers whose own services the SDP records list, for the log: by
/// [`Vendor::services`], [`HINT_SERVICES`] and [`MAKER_SERVICES`]. More than
/// one when makers share one (OPPO's service is realme's too).
pub fn makers_by_service(records: &[bt_host::SdpRecord]) -> Vec<&'static str> {
    let listed = |service: &str| records.iter().flat_map(|r| &r.classes).any(|c| service_matches(service, c));
    let mut makers: Vec<&'static str> = Vec::new();
    let by_vendor = VENDORS.iter().filter(|v| v.services.iter().any(|s| listed(s))).map(|v| v.name);
    let by_hint = HINT_SERVICES.iter().chain(MAKER_SERVICES).filter(|(s, _)| listed(s)).map(|&(_, m)| m);
    for m in by_vendor.chain(by_hint) {
        if !makers.contains(&m) {
            makers.push(m);
        }
    }
    makers
}

/// A Device ID as a line of the log and of Diagnostics: "Sony (0x012D),
/// product 0x0CD3" for a Bluetooth company id, "Sony (USB 0x054C), product
/// 0x0CD3" for a USB vendor id. A chip maker's id ([`probe::CHIP_MAKERS`])
/// says so: it tells nothing of the brand.
pub fn device_id_text(d: DeviceId) -> String {
    let maker = match d.source {
        ID_SOURCE_BLUETOOTH => match bt_host::chips::company_name(d.vendor) {
            Some(name) => format!("{name} (0x{:04X})", d.vendor),
            None => format!("company 0x{:04X}", d.vendor),
        },
        ID_SOURCE_USB => match usb_vendor_name(d.vendor) {
            Some(name) => format!("{name} (USB 0x{:04X})", d.vendor),
            None => format!("USB 0x{:04X}", d.vendor),
        },
        other => format!("source {other}, 0x{:04X}", d.vendor),
    };
    let chip = if probe::CHIP_MAKERS.contains(&(d.source, d.vendor)) { ", chip maker" } else { "" };
    format!("{maker}, product 0x{:04X}{chip}", d.product)
}

/// Makers of headphones and headsets by the USB vendor id some give in their
/// Device ID record (usb.ids), and the chip makers among those ids
pub fn usb_vendor_name(vid: u16) -> Option<&'static str> {
    Some(match vid {
        0x03F0 => "HP",
        0x041E => "Creative",
        0x045E => "Microsoft",
        0x046D => "Logitech",
        0x0471 => "Philips",
        0x047F => "Plantronics",
        0x0499 => "Yamaha",
        0x04DA => "Panasonic",
        0x04E8 => "Samsung",
        0x054C => "Sony",
        0x05A6 => "Cisco",
        0x05A7 => "Bose",
        0x05AC => "Apple",
        0x05FC => "Harman",
        0x0909 => "Audio-Technica",
        0x0A12 => "Qualcomm (CSR)",
        0x0B0E => "GN Netcom (Jabra)",
        0x0CD4 => "Bang & Olufsen",
        0x1038 => "SteelSeries",
        0x10F5 => "Turtle Beach",
        0x12D1 => "Huawei",
        0x1377 => "Sennheiser",
        0x1395 => "DSEA (EPOS)",
        0x14ED => "Shure",
        0x1532 => "Razer",
        0x154E => "D&M (Denon)",
        0x18D1 => "Google",
        0x1915 => "Nordic Semiconductor",
        0x19B5 => "Bowers & Wilkins",
        0x1B1C => "Corsair",
        0x2166 => "JVC Kenwood",
        0x22D9 => "OPPO",
        0x22E8 => "Cambridge Audio",
        0x2717 => "Xiaomi",
        0x2972 => "FiiO",
        0x2A70 => "OnePlus",
        _ => return None,
    })
}

pub fn vendor(id: &str) -> Option<&'static Vendor> {
    VENDORS.iter().find(|v| v.id == id)
}

impl Vendor {
    /// Whether a Device ID is one of this vendor's
    pub fn made(&self, d: DeviceId) -> bool {
        self.ids.contains(&(d.source, d.vendor))
    }

    /// Whether SDP records list a service only this vendor's earbuds have
    pub fn lists_own_service(&self, records: &[bt_host::SdpRecord]) -> bool {
        records.iter().flat_map(|r| &r.classes).any(|c| self.services.iter().any(|s| service_matches(s, c)))
    }

    /// Its control session, unless that was not tried with real headphones
    /// ([`Vendor::untested`], [`UNTESTED_CONTROL`]) and `developer` mode is
    /// off
    pub fn control_in(&self, developer: bool) -> Option<&control::Control> {
        let untested = self.untested || UNTESTED_CONTROL.contains(&self.id);
        self.control.as_ref().filter(|_| developer || !untested)
    }
}

/// Whether a service class is the one of a [`Vendor::services`] entry
fn service_matches(service: &str, class: &str) -> bool {
    match service.strip_suffix('*') {
        Some(prefix) => class.get(..prefix.len()).is_some_and(|c| c.eq_ignore_ascii_case(prefix)),
        None => class.eq_ignore_ascii_case(service),
    }
}

/// The vendor whose id a Device ID record gives
pub fn of(d: DeviceId) -> Option<&'static Vendor> {
    VENDORS.iter().find(|v| v.made(d))
}

/// The vendor whose own codec is among these company IDs
/// ([`codec::caps::RemoteCaps::vendor_codec_ids`])
pub fn of_vendor_codecs(vendor_codec_ids: &[u32]) -> Option<&'static Vendor> {
    VENDORS.iter().find(|v| v.owns_vendor_codec(vendor_codec_ids))
}

/// What makes a device a vendor's, or not ([`Vendor::claim`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// Its Device ID is one of the vendor's
    DeviceId,
    /// It lists the vendor's own service and gives no Device ID
    ServiceWithoutDeviceId,
    /// It lists the vendor's own service, and its Device ID names another
    /// maker (often the chip's): only for vendors with
    /// [`Vendor::service_over_device_id`], and not when that maker is a
    /// vendor that lists the same service as its own
    ServiceOverDeviceId,
    /// It gives no Device ID this time and lists no service of the
    /// vendor's, and an earlier connection gave the vendor's Device ID (or
    /// listed the vendor's own codec): Huawei FreeClip 2 leave their Device
    /// ID record out now and then (issue #842)
    EarlierDeviceId,
    /// It lists a codec of the vendor's own ([`VENDOR_CODEC_IDS`]) and gives
    /// no Device ID or a chip maker's: FreeBuds Pro 5 leave their Device ID
    /// record out now and then too
    VendorCodec,
    /// Its classic address is in a block the IEEE registered to the vendor
    /// ([`ADDRESS_BLOCKS`]), and nothing else tells
    AddressBlock,
    /// Neither: another maker's Device ID, or no Device ID and no service of
    /// the vendor's
    Neither,
}

/// Address blocks (the first three bytes of a public address) the IEEE
/// registered to a vendor, by vendor id: an id the maker was given, as a
/// Device ID, and never a name. Only for makers whose earbuds give no
/// Device ID and list no service of their own.
const ADDRESS_BLOCKS: &[(&str, [u8; 3])] = &[(TOZO, [0x94, 0x4B, 0xF8]), (TOZO, [0x58, 0xFC, 0xC6])];

/// The company ID (Bluetooth SIG) of a vendor's own A2DP codecs, by vendor
/// id. Only codecs no other maker's earbuds carry: not LDAC (Sony's id, in
/// earbuds of many makers).
const VENDOR_CODEC_IDS: &[(&str, u32)] = &[(HUAWEI, 0x027D)];

impl Claim {
    /// Whether the device is the vendor's
    pub fn theirs(self) -> bool {
        self != Claim::Neither
    }
}

impl Vendor {
    /// Whether a device with this Device ID (if any), listing the vendor's
    /// own service or not, is the vendor's while its mode is Auto: its
    /// Device ID is one of the vendor's; or it gives no Device ID and lists
    /// the vendor's own service; or, for a vendor with
    /// [`Vendor::service_over_device_id`], it lists that service whatever
    /// maker its Device ID names, unless that maker is a vendor that lists
    /// the same service (realme and OPPO); or it gives no Device ID and gave
    /// the vendor's before (`gave_before`)
    pub fn claim(&self, d: Option<DeviceId>, lists_own_service: bool, gave_before: bool) -> Claim {
        match d {
            Some(d) if self.made(d) => Claim::DeviceId,
            None if lists_own_service => Claim::ServiceWithoutDeviceId,
            None if gave_before => Claim::EarlierDeviceId,
            Some(d) if lists_own_service && self.service_over_device_id && !self.shares_service_with_maker_of(d) => {
                Claim::ServiceOverDeviceId
            }
            _ => Claim::Neither,
        }
    }

    /// Whether the classic address `addr` is in one of the vendor's
    /// registered address blocks ([`ADDRESS_BLOCKS`])
    pub fn owns_address(&self, addr: [u8; 6]) -> bool {
        ADDRESS_BLOCKS.iter().any(|&(id, block)| id == self.id && addr[..3] == block)
    }

    /// [`Vendor::claim`] for the device at the classic address `addr`; when
    /// nothing of that tells (no Device ID, or a chip maker's:
    /// [`probe::no_maker`]), [`Claim::AddressBlock`] for an address in one of
    /// the vendor's blocks. A Device ID that names another maker wins over
    /// the address.
    pub fn claim_at(&self, addr: [u8; 6], d: Option<DeviceId>, lists_own_service: bool, gave_before: bool) -> Claim {
        self.claim_with(addr, d, lists_own_service, gave_before.then_some(self.id), &[])
    }

    /// Whether one of these codec company IDs is the vendor's own
    /// ([`VENDOR_CODEC_IDS`])
    pub fn owns_vendor_codec(&self, vendor_codec_ids: &[u32]) -> bool {
        VENDOR_CODEC_IDS.iter().any(|&(id, vid)| id == self.id && vendor_codec_ids.contains(&vid))
    }

    /// [`Vendor::claim_at`], with `kept` the vendor an earlier connection
    /// gave ([`crate::stream::KnownCodecs::vendor`]); when nothing else
    /// tells and no other vendor was kept, [`Claim::VendorCodec`] for a
    /// device that lists the vendor's own codec (`vendor_codec_ids`)
    pub fn claim_with(
        &self,
        addr: [u8; 6],
        d: Option<DeviceId>,
        lists_own_service: bool,
        kept: Option<&str>,
        vendor_codec_ids: &[u32],
    ) -> Claim {
        let other_kept = kept.is_some_and(|k| k != self.id);
        match self.claim(d, lists_own_service, kept == Some(self.id)) {
            Claim::Neither if probe::no_maker(d) && !other_kept && self.owns_vendor_codec(vendor_codec_ids) => {
                Claim::VendorCodec
            }
            Claim::Neither if probe::no_maker(d) && self.owns_address(addr) => Claim::AddressBlock,
            claim => claim,
        }
    }

    /// Whether the Device ID names another vendor that lists one of this
    /// vendor's services as its own (OPPO's service, realme's too): the
    /// device is that vendor's
    fn shares_service_with_maker_of(&self, d: DeviceId) -> bool {
        of(d).is_some_and(|o| o.id != self.id && o.services.iter().any(|s| self.services.contains(s)))
    }
}

/// When a vendor's protocol is used
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// For the earbuds whose Device ID or own service tells them
    /// ([`Vendor::claim`]), or, for a maker of [`probe::PROBES`], whose
    /// answer to its probe does
    #[default]
    Auto,
    /// For any earbuds, whatever their Device ID
    Always,
    Never,
}

/// Developer mode's override of one vendor
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Override {
    pub mode: Mode,
    /// Its options turned on ([`Vendor::options`])
    pub options: Vec<String>,
}

impl Override {
    pub fn is_default(&self) -> bool {
        self.mode == Mode::Auto && self.options.is_empty()
    }
}

/// By vendor id; absent: the default
pub type Overrides = BTreeMap<String, Override>;

static OVERRIDES: RwLock<Overrides> = RwLock::new(BTreeMap::new());

/// Sets the overrides in force (none while developer mode is off); logs
/// when they change
pub fn set_overrides(mut o: Overrides) {
    o.retain(|id, v| vendor(id).is_some() && !v.is_default());
    let mut cur = OVERRIDES.write().unwrap_or_else(|e| e.into_inner());
    if *cur != o {
        if o.is_empty() {
            tracing::info!("vendor overrides: off");
        } else {
            tracing::warn!("vendor overrides: {o:?}");
        }
        *cur = o;
    }
}

/// When the vendor's protocol is used now
pub fn mode(id: &str) -> Mode {
    OVERRIDES.read().unwrap_or_else(|e| e.into_inner()).get(id).map_or(Mode::Auto, |o| o.mode)
}

/// Whether one of the vendor's options is on now
pub fn option(id: &str, option: &str) -> bool {
    OVERRIDES.read().unwrap_or_else(|e| e.into_inner()).get(id).is_some_and(|o| o.options.iter().any(|x| x == option))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_by_vendor_id() {
        let mut o = Overrides::new();
        o.insert(OPPO.into(), Override { mode: Mode::Always, options: vec![OPPO_EVERY_CONNECTION.into()] });
        o.insert(HUAWEI.into(), Override::default());
        o.insert("acme".into(), Override { mode: Mode::Never, options: Vec::new() });
        set_overrides(o);
        assert_eq!(mode(OPPO), Mode::Always);
        assert!(option(OPPO, OPPO_EVERY_CONNECTION));
        assert_eq!(mode(HUAWEI), Mode::Auto);
        // Unknown vendors and defaults are not kept
        assert_eq!(OVERRIDES.read().unwrap().len(), 1);
        set_overrides(Overrides::new());
        assert_eq!(mode(OPPO), Mode::Auto);
        assert!(!option(OPPO, OPPO_EVERY_CONNECTION));
    }

    #[test]
    fn control_sessions_only_in_developer_mode() {
        // Huawei's LDAC and low latency requests, OPPO's Hi-Res and vivo's
        // game mode are for everyone, their control sessions are not
        for id in [HUAWEI, OPPO, VIVO] {
            let v = vendor(id).unwrap();
            assert!(!v.untested && v.control.is_some(), "{id}");
        }
        for v in VENDORS.iter().filter(|v| v.control.is_some()) {
            assert!(v.control_in(true).is_some(), "{}", v.id);
            // Every control session is developer mode's so far
            assert!(v.control_in(false).is_none(), "{}", v.id);
        }
        // A vendor without one (Apple's earbuds have a channel of their own)
        assert!(vendor(APPLE).unwrap().control_in(true).is_none());
    }

    #[test]
    fn earbuds_without_a_device_id_by_their_own_service() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let oppo = vendor(OPPO).unwrap();
        // As OnePlus Buds 4 list it (issue #663)
        assert!(oppo.lists_own_service(&[record("0000110b-0000-1000-8000-00805f9b34fb"), record(oppo::OWN_SERVICE)]));
        // The shared GAIA-style service tells no vendor
        assert!(!oppo.lists_own_service(&[record("00001107-d102-11e1-9b23-00025b00a5a5")]));
        assert!(!vendor(HUAWEI).unwrap().lists_own_service(&[record(oppo::OWN_SERVICE)]));
        // vivo's own service, in the case its SDP gives it (issue #814)
        let vivo = vendor(VIVO).unwrap();
        assert!(vivo.lists_own_service(&[record("00000837-D102-11E1-9B23-00025B00A5A5")]));
        assert!(!vivo.lists_own_service(&[record(oppo::OWN_SERVICE)]));
        // Only vivo's service counts over another maker's Device ID among
        // the tested vendors: the TWS 5 Pro's names Bestechnic (issue #814).
        // Sony's, Nothing's, Soundcore's, Edifier's and Sennheiser's too
        // (developer mode only), realme's and Xiaomi's
        let over: Vec<&str> = VENDORS.iter().filter(|v| v.service_over_device_id).map(|v| v.id).collect();
        assert_eq!(over, [VIVO, SONY, NOTHING, SOUNDCORE, EDIFIER, SENNHEISER, REALME, XIAOMI]);
        let xiaomi = vendor(XIAOMI).unwrap();
        assert!(xiaomi.lists_own_service(&[record("0000FD2D-0000-1000-8000-00805F9B34FB")]));
        assert!(!xiaomi.lists_own_service(&[record("00001101-0000-1000-8000-008584d01810")]));
        // Either of Sony's two control services
        let sony = vendor(SONY).unwrap();
        assert!(sony.lists_own_service(&[record("956C7B26-D49A-4BA8-B03F-B17D393CB6E2")]));
        assert!(sony.lists_own_service(&[record(sony::SERVICE_V1)]));
        assert!(!sony.lists_own_service(&[record(oppo::OWN_SERVICE)]));
        let nothing = vendor(NOTHING).unwrap();
        assert!(nothing.lists_own_service(&[record("AEAC4A03-DFF5-498F-843A-34487CF133EB")]));
        assert!(!nothing.lists_own_service(&[record(sony::SERVICE_V2)]));
        // EarFun's serial port service is not theirs alone
        assert!(!vendor(EARFUN).unwrap().lists_own_service(&[record("00001101-0000-1000-8000-00805f9b34fb")]));
    }

    #[test]
    fn a_service_by_its_prefix() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let soundcore = vendor(SOUNDCORE).unwrap();
        // Any model's digits, in either case
        assert!(soundcore.lists_own_service(&[record("0cf12d31-fac3-4553-bd80-d6832e7b3947")]));
        assert!(soundcore.lists_own_service(&[record("0CF12D31-FAC3-4553-BD80-D6832E7D1402")]));
        // Another digit before the model's, or another service
        assert!(!soundcore.lists_own_service(&[record("0cf12d31-fac3-4553-bd80-d6832e6b3947")]));
        assert!(!soundcore.lists_own_service(&[record("00001101-0000-1000-8000-00805f9b34fb")]));
        assert!(!soundcore.lists_own_service(&[record("0cf12d31")]));
        assert!(!vendor(SONY).unwrap().lists_own_service(&[record("0cf12d31-fac3-4553-bd80-d6832e7b3947")]));
        // Without the star, a whole UUID only
        assert!(!service_matches("0cf12d31-fac3-4553-bd80-d6832e7", "0cf12d31-fac3-4553-bd80-d6832e7b3947"));
    }

    #[test]
    fn own_service_over_a_chip_makers_device_id() {
        let id = |vendor| Some(DeviceId { source: ID_SOURCE_BLUETOOTH, vendor, product: 1 });
        for v in [VIVO, SONY, NOTHING, SOUNDCORE, EDIFIER, SENNHEISER] {
            let v = vendor(v).unwrap();
            let own = Some(DeviceId { source: v.ids[0].0, vendor: v.ids[0].1, product: 1 });
            assert_eq!(v.claim(own, false, false), Claim::DeviceId, "{}", v.id);
            assert_eq!(v.claim(None, true, false), Claim::ServiceWithoutDeviceId, "{}", v.id);
            // The chip's maker (Qualcomm, Airoha, Bestechnic), or another
            // vendor's id: the service tells them
            for other in [0x000A, 0x0094, 0x02B0, 0x027D] {
                assert_eq!(v.claim(id(other), true, false), Claim::ServiceOverDeviceId, "{}", v.id);
                assert_eq!(v.claim(id(other), false, false), Claim::Neither, "{}", v.id);
            }
            assert_eq!(v.claim(None, false, false), Claim::Neither, "{}", v.id);
        }
        // OPPO goes by the Device ID when there is one (and Huawei, Apple
        // and EarFun list no service of their own)
        let oppo = vendor(OPPO).unwrap();
        assert_eq!(oppo.claim(id(0x000A), true, false), Claim::Neither);
        assert_eq!(oppo.claim(None, true, false), Claim::ServiceWithoutDeviceId);
        assert_eq!(oppo.claim(id(0x079A), false, false), Claim::DeviceId);
        for v in
            [HUAWEI, APPLE, EARFUN, TECHNICS, AUDIO_TECHNICA, UGREEN, FIIO, CAMBRIDGE_AUDIO, SOUNDPEATS, QCY, MOONDROP]
        {
            assert!(vendor(v).unwrap().services.is_empty());
        }
        assert!(Claim::ServiceOverDeviceId.theirs() && !Claim::Neither.theirs());
        // No Device ID this time, the vendor's one before: theirs; another
        // maker's Device ID now is not (issue #842)
        let huawei = vendor(HUAWEI).unwrap();
        assert_eq!(huawei.claim(None, false, true), Claim::EarlierDeviceId);
        assert!(Claim::EarlierDeviceId.theirs());
        assert_eq!(huawei.claim(id(0x000A), false, true), Claim::Neither);
    }

    #[test]
    fn sennheiser_and_realme_by_their_own_service() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let id = |source, vendor| Some(DeviceId { source, vendor, product: 1 });
        // Sennheiser's GAIA service under a chip maker's Device ID (Qualcomm)
        let sennheiser = vendor(SENNHEISER).unwrap();
        let listed = sennheiser.lists_own_service(&[record("A2129FF3-081B-4C45-8AFE-469D9C4842EC")]);
        assert!(listed);
        assert_eq!(sennheiser.claim(id(ID_SOURCE_BLUETOOTH, 0x000A), listed, false), Claim::ServiceOverDeviceId);
        assert_eq!(sennheiser.claim(id(ID_SOURCE_USB, 0x1377), false, false), Claim::DeviceId);
        // Qualcomm's shared GAIA service is not theirs
        assert!(!sennheiser.lists_own_service(&[record("00001107-d102-11e1-9b23-00025b00a5a5")]));
        // realme: their 16-bit service over Bestechnic's Device ID
        let realme = vendor(REALME).unwrap();
        assert!(realme.lists_own_service(&[record(realme::SERVICE)]));
        assert_eq!(realme.claim(id(ID_SOURCE_BLUETOOTH, 0x02B0), true, false), Claim::ServiceOverDeviceId);
    }

    #[test]
    fn oppos_service_for_realme_and_oppo() {
        let records = |classes: &[&str], id: Option<(u16, u16)>| {
            let mut r: Vec<bt_host::SdpRecord> = classes
                .iter()
                .map(|c| bt_host::SdpRecord { classes: vec![c.to_string()], ..Default::default() })
                .collect();
            if let Some((source, vendor)) = id {
                r.push(bt_host::SdpRecord {
                    device_id: Some(DeviceId { source, vendor, product: 0 }),
                    ..Default::default()
                });
            }
            r
        };
        let claims = |r: &[bt_host::SdpRecord]| {
            let d = bt_host::device_id(r);
            [vendor(REALME).unwrap(), vendor(OPPO).unwrap()].map(|v| v.claim(d, v.lists_own_service(r), false))
        };
        let serial = "00001101-0000-1000-8000-00805f9b34fb";
        // realme Buds Air7: OPPO's service and Bestechnic's Device ID. realme
        // takes it for noise control (its product id decides what is
        // offered). The Hi-Res path needs the X3 product ID before a write.
        let air7 = records(&["0000079A-D102-11E1-9B23-00025B00A5A5", serial], Some((ID_SOURCE_BLUETOOTH, 0x02B0)));
        assert_eq!(claims(&air7), [Claim::ServiceOverDeviceId, Claim::Neither]);
        // realme Buds T200x: Jieli's Device ID, the same
        let t200x = records(&[oppo::OWN_SERVICE, serial], Some((ID_SOURCE_BLUETOOTH, 0x05D6)));
        assert_eq!(claims(&t200x), [Claim::ServiceOverDeviceId, Claim::Neither]);
        // OnePlus Buds 4: OPPO's service and no Device ID. Both: OPPO's Hi-Res
        // switch as before (issue #663), realme's noise control for OnePlus'
        // own modes only
        let buds4 = records(&[oppo::OWN_SERVICE, serial], None);
        assert_eq!(claims(&buds4), [Claim::ServiceWithoutDeviceId, Claim::ServiceWithoutDeviceId]);
        // OPPO earbuds with OPPO's Device ID (the Hi-Res switch of issue
        // #237): OPPO's alone, the service shared with realme notwithstanding
        // (developer mode's Never for OPPO leaves them alone)
        for oppo_id in [(ID_SOURCE_BLUETOOTH, 0x079A), (ID_SOURCE_BLUETOOTH, 0x072F), (ID_SOURCE_USB, 0x22D9)] {
            let enco = records(&[oppo::OWN_SERVICE, realme::SERVICE], Some(oppo_id));
            assert_eq!(claims(&enco), [Claim::Neither, Claim::DeviceId], "{oppo_id:?}");
        }
        // OPPO's Device ID without the service: OPPO's only
        let enco_no_service = records(&[serial], Some((ID_SOURCE_BLUETOOTH, 0x079A)));
        assert_eq!(claims(&enco_no_service), [Claim::Neither, Claim::DeviceId]);
        // The serial port, the shared GAIA-style service, another maker's
        // service: neither
        for other in [serial, "00001107-d102-11e1-9b23-00025b00a5a5", nothing::SERVICE] {
            let r = records(&[other], Some((ID_SOURCE_BLUETOOTH, 0x02B0)));
            assert_eq!(claims(&r), [Claim::Neither, Claim::Neither], "{other}");
        }
        // OPPO's service tells no app hint: realme's app is not OPPO's
        assert_eq!(app_hint_for(&air7, CodecKind::Ldac), None);
    }

    #[test]
    fn switches_and_hints() {
        // Untested switches so far
        let switched: Vec<_> = VENDORS.iter().filter(|v| v.switch.is_some()).map(|v| (v.id, v.untested)).collect();
        assert_eq!(
            switched,
            [
                (SONY, true),
                (NOTHING, true),
                (SOUNDCORE, true),
                (EARFUN, true),
                (TECHNICS, true),
                (EDIFIER, true),
                (AUDIO_TECHNICA, true),
                (UGREEN, true),
                (FIIO, true),
                (CAMBRIDGE_AUDIO, true),
                (SOUNDPEATS, true),
                (QCY, true),
                (MOONDROP, true)
            ]
        );
        let id = |source, vendor| DeviceId { source, vendor, product: 0 };
        assert_eq!(app_hint(id(1, 0x012D), CodecKind::Ldac), Some("Sony"));
        assert_eq!(app_hint(id(2, 0x054C), CodecKind::Ldac), Some("Sony"));
        assert_eq!(app_hint(id(1, 0x012D), CodecKind::AptxHd), None);
        assert_eq!(app_hint(id(1, 0x0D72), CodecKind::AptxAdaptive), Some("EarFun"));
        assert_eq!(app_hint(id(1, 0x0CCB), CodecKind::LhdcV5), Some("Nothing"));
        assert_eq!(app_hint(id(1, 0x0CC2), CodecKind::Ldac), Some("Soundcore"));
        assert_eq!(app_hint(id(1, 0x038F), CodecKind::LhdcV5), Some("Xiaomi"));
        assert_eq!(app_hint(id(1, 0x003A), CodecKind::Ldac), Some("Technics"));
        assert_eq!(app_hint(id(2, 0x04DA), CodecKind::Ldac), Some("Technics"));
        assert_eq!(app_hint(id(1, 0x003A), CodecKind::AptxAdaptive), None);
        assert_eq!(app_hint(id(1, 0x0618), CodecKind::AptxAdaptive), Some("Audio-Technica"));
        assert_eq!(app_hint(id(1, 0x07E0), CodecKind::LhdcV5), Some("Edifier"));
        assert_eq!(app_hint(id(2, 0x22E8), CodecKind::Ldac), Some("Cambridge Audio"));
        assert_eq!(app_hint(id(1, 0x04A5), CodecKind::AptxHd), Some("FiiO Control"));
        // Each maker once, under one source each
        for h in APP_HINTS {
            assert_eq!(APP_HINTS.iter().filter(|x| x.ids.iter().any(|i| h.ids.contains(i))).count(), 1, "{}", h.app);
        }
        // The chip's maker (Qualcomm, Airoha, BES), another source, Huawei: none
        assert_eq!(app_hint(id(1, 0x000A), CodecKind::Ldac), None);
        assert_eq!(app_hint(id(1, 0x0094), CodecKind::Ldac), None);
        assert_eq!(app_hint(id(1, 0x02B0), CodecKind::Ldac), None);
        assert_eq!(app_hint(id(2, 0x012D), CodecKind::Ldac), None);
        assert_eq!(app_hint(id(1, 0x027D), CodecKind::Ldac), None);
    }

    #[test]
    fn hints_by_a_makers_own_service() {
        let records = |classes: &[&str], id: Option<(u16, u16)>| {
            let mut r = vec![bt_host::SdpRecord {
                classes: classes.iter().map(|c| c.to_string()).collect(),
                ..Default::default()
            }];
            if let Some((source, vendor)) = id {
                r.push(bt_host::SdpRecord {
                    device_id: Some(DeviceId { source, vendor, product: 0 }),
                    ..Default::default()
                });
            }
            r
        };
        // Bestechnic's default record, as on Nothing, Soundcore and realme
        // earbuds: their own service tells the maker
        let bes = Some((ID_SOURCE_BLUETOOTH, 0x02B0));
        assert_eq!(app_hint_for(&records(&[nothing::SERVICE], bes), CodecKind::LhdcV5), Some("Nothing"));
        assert_eq!(
            app_hint_for(&records(&["0CF12D31-FAC3-4553-BD80-D6832E7B3957"], bes), CodecKind::Ldac),
            Some("Soundcore")
        );
        assert_eq!(
            app_hint_for(&records(&["0000FD2D-0000-1000-8000-00805F9B34FB"], None), CodecKind::Ldac),
            Some("Xiaomi")
        );
        assert_eq!(
            app_hint_for(&records(&["000008a4-0000-1000-8000-00805f9b34fb"], bes), CodecKind::LhdcV5),
            Some("realme")
        );
        assert_eq!(app_hint_for(&records(&[sony::SERVICE_V1], None), CodecKind::Ldac), Some("Sony"));
        // A codec that maker's app does not hide
        assert_eq!(app_hint_for(&records(&[sony::SERVICE_V2], bes), CodecKind::LhdcV5), None);
        // The Device ID comes first
        assert_eq!(app_hint_for(&records(&[], Some((ID_SOURCE_USB, 0x054C))), CodecKind::Ldac), Some("Sony"));
        // Services many makers' earbuds list tell nothing: Fast Pair's, the
        // serial port, Qualcomm's GAIA, OPPO's (also on realme earbuds)
        for shared in [
            "df21fe2c-2515-4fdb-8886-f12c4d67927c",
            "00001101-0000-1000-8000-00805f9b34fb",
            "00001107-d102-11e1-9b23-00025b00a5a5",
            oppo::OWN_SERVICE,
        ] {
            assert_eq!(app_hint_for(&records(&[shared], bes), CodecKind::Ldac), None, "{shared}");
        }
        // Each service's app has a hint
        for (_, app) in HINT_SERVICES {
            assert!(APP_HINTS.iter().any(|h| h.app == *app), "{app}");
        }
    }

    #[test]
    fn device_id_as_text() {
        let id = |source, vendor, product| DeviceId { source, vendor, product };
        assert_eq!(device_id_text(id(1, 0x012D, 0x0CD3)), "Sony (0x012D), product 0x0CD3");
        assert_eq!(device_id_text(id(1, 0x0094, 1)), "Airoha (0x0094), product 0x0001, chip maker");
        assert_eq!(device_id_text(id(1, 0x02B0, 0)), "Bestechnic (BES) (0x02B0), product 0x0000, chip maker");
        assert_eq!(device_id_text(id(1, 0xFFFE, 2)), "company 0xFFFE, product 0x0002");
        assert_eq!(device_id_text(id(2, 0x054C, 0x0CD3)), "Sony (USB 0x054C), product 0x0CD3");
        assert_eq!(device_id_text(id(2, 0x1377, 0x7001)), "Sennheiser (USB 0x1377), product 0x7001");
        assert_eq!(
            device_id_text(id(2, 0x1915, 0xEEEE)),
            "Nordic Semiconductor (USB 0x1915), product 0xEEEE, chip maker"
        );
        assert_eq!(device_id_text(id(2, 0xFFFE, 1)), "USB 0xFFFE, product 0x0001");
        assert_eq!(device_id_text(id(7, 0x0001, 0)), "source 7, 0x0001, product 0x0000");
        // The source counts: Bluetooth 0x054C is no Sony id
        assert!(!device_id_text(id(1, 0x054C, 0)).contains("Sony"));
    }

    #[test]
    fn each_vendor_once() {
        for v in VENDORS {
            assert_eq!(VENDORS.iter().filter(|x| x.id == v.id).count(), 1, "{}", v.id);
        }
        let id = |source, vendor| DeviceId { source, vendor, product: 0 };
        assert_eq!(of(id(1, 0x079A)).map(|v| v.id), Some(OPPO));
        assert_eq!(of(id(1, 0x072F)).map(|v| v.id), Some(OPPO));
        assert_eq!(of(id(1, 0x027D)).map(|v| v.id), Some(HUAWEI));
        assert_eq!(of(id(1, 0x09C6)).map(|v| v.id), Some(HUAWEI));
        assert_eq!(of(id(1, 0x004C)).map(|v| v.id), Some(APPLE));
        assert_eq!(of(id(2, 0x05AC)).map(|v| v.id), Some(APPLE));
        assert_eq!(of(id(1, 0x0837)).map(|v| v.id), Some(VIVO));
        // The source counts: 0x004C of the USB-IF is not Apple
        assert_eq!(of(id(2, 0x004C)).map(|v| v.id), None);
        assert_eq!(of(id(1, 0x012D)).map(|v| v.id), Some(SONY));
        assert_eq!(of(id(2, 0x054C)).map(|v| v.id), Some(SONY));
        assert_eq!(of(id(1, 0x0CCB)).map(|v| v.id), Some(NOTHING));
        assert_eq!(of(id(1, 0x0CC2)).map(|v| v.id), Some(SOUNDCORE));
        assert_eq!(of(id(1, 0x0D72)).map(|v| v.id), Some(EARFUN));
        assert_eq!(of(id(1, 0x003A)).map(|v| v.id), Some(TECHNICS));
        assert_eq!(of(id(2, 0x04DA)).map(|v| v.id), Some(TECHNICS));
        assert_eq!(of(id(1, 0x07E0)).map(|v| v.id), Some(EDIFIER));
        assert_eq!(of(id(1, 0x0618)).map(|v| v.id), Some(AUDIO_TECHNICA));
        assert_eq!(of(id(1, 0x0FA6)).map(|v| v.id), Some(UGREEN));
        assert_eq!(of(id(1, 0x04A5)).map(|v| v.id), Some(FIIO));
        assert_eq!(of(id(1, 0x0B9E)).map(|v| v.id), Some(CAMBRIDGE_AUDIO));
        assert_eq!(of(id(1, 0x0ECB)).map(|v| v.id), Some(JBL));
        // The same number as a USB vendor id is not JBL's Device ID
        assert_eq!(of(id(2, 0x0ECB)).map(|v| v.id), None);
        // Bowers & Wilkins: no Device ID known, developer mode's Always only
        assert!(vendor(BOWERS_WILKINS).is_some_and(|v| v.ids.is_empty() && v.untested));
        assert!(vendor(JBL).is_some_and(|v| v.untested));
        // Airoha, Realtek: the chip makers these build on tell no maker
        assert_eq!(of(id(1, 0x0094)).map(|v| v.id), None);
        assert_eq!(of(id(1, 0x005D)).map(|v| v.id), None);
        // A chip maker's id (Qualcomm)
        assert_eq!(of(id(1, 0x000A)).map(|v| v.id), None);
        for v in VENDORS.iter().filter(|v| !v.ids.is_empty()) {
            assert_eq!(VENDORS.iter().filter(|x| x.ids.iter().any(|i| v.ids.contains(i))).count(), 1, "{}", v.id);
        }
        // Those without ids are claimed in Auto by nothing at all
        for v in VENDORS.iter().filter(|v| v.ids.is_empty()) {
            assert!(v.services.is_empty() && v.untested, "{}", v.id);
            assert_eq!(v.claim(Some(id(1, 0x000A)), false, false), Claim::Neither, "{}", v.id);
            assert_eq!(v.claim(None, false, false), Claim::Neither, "{}", v.id);
        }
    }

    #[test]
    fn huawei_by_its_vendor_codec_id() {
        let huawei = vendor(HUAWEI).unwrap();
        let id = |vendor| Some(DeviceId { source: ID_SOURCE_BLUETOOTH, vendor, product: 1 });
        let claim = |d, kept| huawei.claim_with([0; 6], d, false, kept, &[0x027D]);
        assert_eq!(claim(None, None), Claim::VendorCodec);
        assert_eq!(claim(id(0x05D6), None), Claim::VendorCodec);
        assert_eq!(claim(id(0x012D), None), Claim::Neither);
        assert_eq!(claim(None, Some(SONY)), Claim::Neither);
        for v in VENDORS {
            assert_eq!(v.owns_vendor_codec(&[0x027D]), v.id == HUAWEI);
        }
        assert_eq!(of_vendor_codecs(&[0x027D]).unwrap().id, HUAWEI);
        assert!(of_vendor_codecs(&[0x012D]).is_none());
    }

    #[test]
    fn a_chip_makers_record_alone_tells_no_maker() {
        // Bestechnic's, Jieli's and Qualcomm's SDK defaults, as many brands'
        // earbuds give them, and every other chip maker's id
        let defaults = [(0x02B0, 0x0000), (0x05D6, 0x000A), (0x000A, 0xFFFF), (0x0094, 0x0004)];
        let chips = probe::CHIP_MAKERS.iter().map(|&(s, v)| (s, v, 0)).chain(defaults.map(|(v, p)| (1, v, p)));
        for (source, vendor, product) in chips {
            let d = DeviceId { source, vendor, product };
            assert!(of(d).is_none(), "{d:?}");
            assert!(device_id_text(d).ends_with(", chip maker"), "{d:?}");
            for codec in [CodecKind::Ldac, CodecKind::LhdcV5, CodecKind::AptxAdaptive] {
                assert_eq!(app_hint(d, codec), None, "{d:?}");
            }
            let r = [bt_host::SdpRecord { device_id: Some(d), ..Default::default() }];
            assert!(makers_by_service(&r).is_empty());
            for v in VENDORS {
                assert_eq!(v.claim(Some(d), false, false), Claim::Neither, "{} {d:?}", v.id);
            }
        }
        // No chip maker's id is a vendor's or a hint's
        for &(source, vendor) in probe::CHIP_MAKERS {
            assert!(!VENDORS.iter().any(|v| v.ids.contains(&(source, vendor))));
            assert!(!APP_HINTS.iter().any(|h| h.ids.contains(&(source, vendor))));
        }
    }

    #[test]
    fn makers_by_their_own_services() {
        let records = |classes: &[&str]| {
            vec![bt_host::SdpRecord { classes: classes.iter().map(|c| c.to_string()).collect(), ..Default::default() }]
        };
        assert_eq!(makers_by_service(&records(&["0000FD9A-0000-1000-8000-00805F9B34FB"])), ["Huawei"]);
        assert_eq!(makers_by_service(&records(&["346d5c4b-00c2-4e4c-a679-fd02f02aa148"])), ["Bose"]);
        assert_eq!(makers_by_service(&records(&[nothing::SERVICE])), ["Nothing"]);
        assert_eq!(makers_by_service(&records(&["0cf12d31-fac3-4553-bd80-d6832e7d1402"])), ["Soundcore"]);
        assert_eq!(makers_by_service(&records(&["0000fd2d-0000-1000-8000-00805f9b34fb"])), ["Xiaomi"]);
        // Once each, though both Sony's table entries list it
        assert_eq!(makers_by_service(&records(&[sony::SERVICE_V2, sony::SERVICE_V1])), ["Sony"]);
        // OPPO's service is realme's too: both named
        assert_eq!(makers_by_service(&records(&[oppo::OWN_SERVICE])), ["OPPO", "realme"]);
        // Services of chips, platforms and many makers tell none: Fast Pair,
        // Apple's accessory service, Qualcomm's GAIA, Airoha's, Jieli's and
        // Bestechnic's SDK services, the serial port
        for shared in [
            "df21fe2c-2515-4fdb-8886-f12c4d67927c",
            "00000000-deca-fade-deca-deafdecacaff",
            "00001107-d102-11e1-9b23-00025b00a5a5",
            "00000000-0000-0000-0099-aabbccddeeff",
            "fe010000-1234-5678-abcd-00805f9b34fb",
            "66666666-6666-6666-6666-666666666666",
            "00001101-0000-1000-8000-00805f9b34fb",
        ] {
            assert!(makers_by_service(&records(&[shared])).is_empty(), "{shared}");
        }
    }

    #[test]
    fn usb_vendor_names() {
        assert_eq!(usb_vendor_name(0x054C), Some("Sony"));
        assert_eq!(usb_vendor_name(0x05A7), Some("Bose"));
        assert_eq!(usb_vendor_name(0x0B0E), Some("GN Netcom (Jabra)"));
        assert_eq!(usb_vendor_name(0x1234), None);
        // Every vendor's and hint's USB id has a name
        for (source, vid) in VENDORS.iter().flat_map(|v| v.ids).chain(APP_HINTS.iter().flat_map(|h| h.ids)) {
            if *source == ID_SOURCE_USB {
                assert!(usb_vendor_name(*vid).is_some(), "{vid:04X}");
            }
        }
    }

    #[test]
    fn shokz_claimed_only_by_their_own_company_id() {
        let shokz = vendor(SHOKZ).unwrap();
        let id = |vendor| Some(DeviceId { source: ID_SOURCE_BLUETOOTH, vendor, product: 0 });
        assert_eq!(shokz.claim(id(0x0CAC), false, false), Claim::DeviceId);
        // Bestechnic's and Qualcomm's default records, as Shokz headphones
        // give them, or none: not a claim, whatever services are listed
        // (their service only makes them a candidate for a probe)
        let fef0 = [bt_host::SdpRecord { classes: vec![shokz::SERVICE.into()], ..Default::default() }];
        assert!(!shokz.lists_own_service(&fef0));
        for d in [id(0x02B0), id(0x000A), None] {
            assert_eq!(shokz.claim(d, shokz.lists_own_service(&fef0), false), Claim::Neither);
        }
        assert_eq!(of(id(0x02B0).unwrap()).map(|v| v.id), None);
    }

    #[test]
    fn tozo_by_its_address_blocks() {
        let tozo = vendor(TOZO).unwrap();
        let chip = Some(DeviceId { source: ID_SOURCE_BLUETOOTH, vendor: 0x05D6, product: 1 });
        // Both blocks, with or without a chip maker's Device ID
        for addr in [[0x94, 0x4B, 0xF8, 0xC1, 0x5F, 0x98], [0x58, 0xFC, 0xC6, 0x00, 0x00, 0x01]] {
            assert!(tozo.owns_address(addr));
            assert_eq!(tozo.claim_at(addr, None, false, false), Claim::AddressBlock);
            assert_eq!(tozo.claim_at(addr, chip, false, false), Claim::AddressBlock);
        }
        // Another block, the same bytes elsewhere in the address, the bytes
        // read as a company id in the advert
        for addr in [
            [0x00, 0xA2, 0xD0, 0x00, 0x00, 0x02],
            [0x00, 0x00, 0x00, 0x94, 0x4B, 0xF8],
            [0x06, 0x5C, 0x94, 0x4B, 0xF8, 0x01],
        ] {
            assert!(!tozo.owns_address(addr));
            assert_eq!(tozo.claim_at(addr, None, false, false), Claim::Neither);
        }
        // No other vendor owns them
        for v in VENDORS.iter().filter(|v| v.id != TOZO) {
            assert!(!v.owns_address([0x94, 0x4B, 0xF8, 1, 2, 3]), "{}", v.id);
            assert_eq!(v.claim_at([0x94, 0x4B, 0xF8, 1, 2, 3], None, false, false), Claim::Neither, "{}", v.id);
        }
        // What else tells comes first
        let sony = vendor(SONY).unwrap();
        let own = Some(DeviceId { source: sony.ids[0].0, vendor: sony.ids[0].1, product: 1 });
        assert_eq!(sony.claim_at([0x94, 0x4B, 0xF8, 1, 2, 3], own, false, false), Claim::DeviceId);
        // Another maker's Device ID on an address in TOZO's block: not TOZO's
        assert_eq!(tozo.claim_at([0x94, 0x4B, 0xF8, 1, 2, 3], own, false, false), Claim::Neither);
    }
}
