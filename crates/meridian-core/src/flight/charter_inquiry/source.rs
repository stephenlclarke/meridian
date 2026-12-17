use super::{CALIBRATION, OBSERVATIONS, checksum};

pub(super) const CONVOY_MODEL: &[u8] =
    include_bytes!("../../../../../integration/w06-charter-inquiry/REGISTERED-MODEL.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharterSource {
    GlassMeridian,
    ConvoyWatch,
}

impl CharterSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::GlassMeridian => "Glass Meridian",
            Self::ConvoyWatch => "Convoy Watch",
        }
    }

    pub fn clue_receipt(self) -> &'static str {
        match self {
            Self::GlassMeridian => super::audit::CLUE_RECEIPT,
            Self::ConvoyWatch => "l337.unwritten-route/clue/exchange-service-convoy-watch",
        }
    }

    pub(super) fn archive_identity(self) -> u64 {
        match self {
            Self::GlassMeridian => checksum(OBSERVATIONS),
            Self::ConvoyWatch => checksum(CONVOY_MODEL),
        }
    }

    pub(super) fn calibration_identity(self) -> u64 {
        match self {
            Self::GlassMeridian => checksum(CALIBRATION),
            Self::ConvoyWatch => {
                checksum(b"2bd2c4c198b9820407c3cccd3bfa93deaed6e8b307ec794fb0647e96c0a9e46d")
            }
        }
    }
}

pub(super) const CONVOY_CHANNELS: [(&str, &str, &str); 3] = [
    (
        "l337.wayfarer-service/convoy-watch/archive/convoy-registration-editor",
        "proposed-replica-convoy-registration-editor",
        "814fc813d1a375a942cc3c50788da04431fed080e6e3226a994edef2d894e43c",
    ),
    (
        "l337.wayfarer-service/convoy-watch/archive/convoy-protection-custodian",
        "proposed-replica-convoy-protection-custodian",
        "ddfebf4f4ae019ac852da405f11b2a59062f59d69e7a872293f85d9aae765190",
    ),
    (
        "l337.wayfarer-service/convoy-watch/archive/watch-reference-curator",
        "proposed-replica-watch-reference-curator",
        "f0ba6d607d97680e36df89a35354748a506a31138153773d0be574fd10bcf5b6",
    ),
];
