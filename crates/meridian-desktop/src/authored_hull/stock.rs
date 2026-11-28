//! Authenticated stock packages use the shared presentation loader without entering the local registry.
use super::{
    AuthoredVisual, AvailableModel, HullPackage, ModelPreview, fingerprint, package_presentation,
};
use std::sync::OnceLock;

pub(crate) const SPARROWHAWK_GEOMETRY_KEY: &str =
    "integration/sh030-sparrowhawk/SPARROWHAWK-STUDIO.json";
const SPARROWHAWK_PACKAGE: &[u8] =
    include_bytes!("../../../../integration/sh030-sparrowhawk/SPARROWHAWK-STUDIO.json");
const SPARROWHAWK_FNV: u64 = 0x23b9_dcfc_ce0b_c49c;
pub(crate) const KITE_GEOMETRY_KEY: &str =
    "integration/sh031-kite-interceptor/KITE-INTERCEPTOR-STUDIO.json";
const KITE_PACKAGE: &[u8] =
    include_bytes!("../../../../integration/sh031-kite-interceptor/KITE-INTERCEPTOR-STUDIO.json");
const KITE_FNV: u64 = 0x9209_a322_acda_f89d;
pub(crate) const STAG_GEOMETRY_KEY: &str = "integration/sh035-stag-liner/STAG-LINER-STUDIO.json";
const STAG_PACKAGE: &[u8] =
    include_bytes!("../../../../integration/sh035-stag-liner/STAG-LINER-STUDIO.json");
const STAG_FNV: u64 = 0x42ef_f6ef_984e_79ae;
const STAG_EXPORT_FNV: u64 = 0x8004_d37c_b9ba_bc90;

struct StockDescriptor {
    model: AvailableModel<'static>,
    name: &'static str,
    package: &'static [u8],
    fnv: u64,
    /// Some installed Studio exports exactly omit the reviewed source's terminal LF.
    /// When pinned, authenticate both representations and consume the actual export bytes.
    export_fnv: Option<u64>,
}

macro_rules! stock_package {
    ($id:literal, $name:literal, $path:literal, $fnv:literal) => {
        StockDescriptor {
            model: AvailableModel {
                object: $id,
                geometry_key: $path,
            },
            name: $name,
            package: include_bytes!(concat!("../../../../", $path)),
            fnv: $fnv,
            export_fnv: None,
        }
    };
}

// One descriptor registers a checked-in schema package throughout catalogue, visual lookup and cache.
const DESCRIPTORS: &[StockDescriptor] = &[
    stock_package!(
        "SH001",
        "Mule",
        "integration/sh001-mule/MULE-STUDIO.json",
        0xed65_ba88_2088_aa68
    ),
    stock_package!(
        "SH002",
        "Gyrfalcon Assault",
        "integration/sh002-gyrfalcon-assault/SH002-STUDIO.json",
        0x9a54_a1e2_7442_df8e
    ),
    stock_package!(
        "SH003",
        "Gyrfalcon Command",
        "integration/sh003-gyrfalcon-command/SH003-STUDIO.json",
        0xb624_068f_3998_0c5d
    ),
    stock_package!(
        "SH004",
        "Gyrfalcon Patrol",
        "integration/sh004-gyrfalcon-patrol/SH004-STUDIO.json",
        0x11e5_c139_b24e_cce5
    ),
    stock_package!(
        "SH005",
        "Bison",
        "integration/sh005-bison/SH005-STUDIO.json",
        0x6495_ec70_c70a_29e9
    ),
    stock_package!(
        "SH006",
        "Bison Mk II",
        "integration/sh006-bison-mk-ii/SH006-STUDIO.json",
        0xf003_a330_d9ff_3dcf
    ),
    stock_package!(
        "SH007",
        "Impala Voyager",
        "integration/sh007-impala-voyager/SH007-STUDIO.json",
        0x240d_76b4_197d_8a16
    ),
    stock_package!(
        "SH011",
        "Goshawk Scout",
        "integration/sh011-goshawk-scout/SH011-STUDIO.json",
        0x9923_7568_2ef0_10a7
    ),
    stock_package!(
        "SH024",
        "Peregrine Mk IV",
        "integration/sh024-peregrine-mk-iv/SH024-STUDIO.json",
        0x4825_4bc4_4e1b_a2a7
    ),
    StockDescriptor {
        model: AvailableModel {
            object: "SH026",
            geometry_key: "integration/sh026-harrier/HARRIER-STUDIO.json",
        },
        name: "Harrier",
        package: include_bytes!("../../../../integration/sh026-harrier/HARRIER-STUDIO.json"),
        fnv: 0xf298_120d_ff8b_0eb9,
        export_fnv: Some(0xc7f8_4205_5427_bfe9),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH027",
            geometry_key: "integration/sh027-ibex/IBEX-STUDIO.json",
        },
        name: "Ibex",
        package: include_bytes!("../../../../integration/sh027-ibex/IBEX-STUDIO.json"),
        fnv: 0x40a4_dcd8_ccc1_1d7b,
        export_fnv: Some(0x9ef6_84dd_3023_c113),
    },
    stock_package!(
        "SH028",
        "Lion Citadel",
        "integration/sh028-lion-citadel/SH028-STUDIO.json",
        0x97da_8cb8_7afd_c247
    ),
    StockDescriptor {
        model: AvailableModel {
            object: "SH029",
            geometry_key: "integration/sh029-okapi/OKAPI-STUDIO.json",
        },
        name: "Okapi",
        package: include_bytes!("../../../../integration/sh029-okapi/OKAPI-STUDIO.json"),
        fnv: 0xd143_817b_19e2_81b8,
        export_fnv: Some(0x0f1c_2813_b424_6b62),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH030",
            geometry_key: SPARROWHAWK_GEOMETRY_KEY,
        },
        name: "Sparrowhawk",
        package: SPARROWHAWK_PACKAGE,
        fnv: SPARROWHAWK_FNV,
        export_fnv: None,
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH031",
            geometry_key: KITE_GEOMETRY_KEY,
        },
        name: "Kite Interceptor",
        package: KITE_PACKAGE,
        fnv: KITE_FNV,
        export_fnv: None,
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH032",
            geometry_key: "integration/sh032-panther-explorer/PANTHER-EXPLORER-STUDIO.json",
        },
        name: "Panther Explorer",
        package: include_bytes!(
            "../../../../integration/sh032-panther-explorer/PANTHER-EXPLORER-STUDIO.json"
        ),
        fnv: 0xaa3d_d2dd_2f51_842f,
        export_fnv: Some(0x6edf_da7a_5443_dd9f),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH033",
            geometry_key: "integration/sh033-panther-scout/PANTHER-SCOUT-STUDIO.json",
        },
        name: "Panther Scout",
        package: include_bytes!(
            "../../../../integration/sh033-panther-scout/PANTHER-SCOUT-STUDIO.json"
        ),
        fnv: 0xc92a_0036_3138_2c1b,
        export_fnv: Some(0x32b7_c3fd_2e9a_e7f3),
    },
    stock_package!(
        "SH034",
        "Frog Station",
        "integration/sh034-frog-station/SH034-STUDIO.json",
        0xa086_c50e_ae11_2a12
    ),
    StockDescriptor {
        model: AvailableModel {
            object: "SH035",
            geometry_key: STAG_GEOMETRY_KEY,
        },
        name: "Stag Liner",
        package: STAG_PACKAGE,
        fnv: STAG_FNV,
        export_fnv: Some(STAG_EXPORT_FNV),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH036",
            geometry_key: "integration/sh036-zebu/ZEBU-STUDIO.json",
        },
        name: "Zebu",
        package: include_bytes!("../../../../integration/sh036-zebu/ZEBU-STUDIO.json"),
        fnv: 0x2bcf_0d5b_18d3_a2e3,
        export_fnv: Some(0x5899_4314_ce9f_621b),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH037",
            geometry_key: "integration/sh037-vulture-mk-i/VULTURE-MK-I-STUDIO.json",
        },
        name: "Vulture Mk I",
        package: include_bytes!(
            "../../../../integration/sh037-vulture-mk-i/VULTURE-MK-I-STUDIO.json"
        ),
        fnv: 0x01f6_2189_9c6a_8042,
        export_fnv: Some(0x31e2_879a_813e_09bc),
    },
    stock_package!(
        "SH038",
        "Vulture Mk II",
        "integration/sh038-vulture-mk-ii/ORIGINAL-INSPECTION.json",
        0xbf21_a600_ba1f_c57d
    ),
    stock_package!(
        "SH039",
        "Vulture Mk III",
        "integration/sh039-vulture-mk-iii/ORIGINAL-INSPECTION.json",
        0xd022_46bf_8021_1278
    ),
    StockDescriptor {
        model: AvailableModel {
            object: "SH040",
            geometry_key: "integration/sh040-newt-escape-pod/NEWT-STUDIO.json",
        },
        name: "Newt Escape Pod",
        package: include_bytes!("../../../../integration/sh040-newt-escape-pod/NEWT-STUDIO.json"),
        fnv: 0x1d4b_3fc5_f278_e6db,
        export_fnv: Some(0x25ca_64a6_69e6_6233),
    },
    StockDescriptor {
        model: AvailableModel {
            object: "SH041",
            geometry_key: "integration/sh041-serval-fighter/SERVAL-STUDIO.json",
        },
        name: "Serval Fighter",
        package: include_bytes!("../../../../integration/sh041-serval-fighter/SERVAL-STUDIO.json"),
        fnv: 0xf221_6ff4_c936_a648,
        export_fnv: Some(0x8ab8_fc60_7d39_cc92),
    },
    stock_package!(
        "SH042",
        "Saker",
        "integration/sh042-saker/SAKER-STUDIO.json",
        0xa5a7_2dc4_6ce5_3390
    ),
    stock_package!(
        "SH043",
        "Eagle Cruiser",
        "integration/sh043-eagle-cruiser/EAGLE-CRUISER-STUDIO.json",
        0x9d7f_ab16_fabc_7bb9
    ),
    stock_package!(
        "SH044",
        "Harpy Assault",
        "integration/sh044-harpy-assault/HARPY-ASSAULT-STUDIO.json",
        0x8c13_9724_2d88_54f2
    ),
    stock_package!(
        "SH045",
        "Erne Corvette",
        "integration/sh045-erne-corvette/ERNE-CORVETTE-STUDIO.json",
        0x3dcd_bebd_ec10_ccf7
    ),
    stock_package!(
        "SH046",
        "Harpy Dropship",
        "integration/sh046-harpy-dropship/HARPY-DROPSHIP-STUDIO.json",
        0x331a_7266_78b7_b074
    ),
    stock_package!(
        "SH047",
        "Harpy Gunship",
        "integration/sh047-harpy-gunship/HARPY-GUNSHIP-STUDIO.json",
        0x4e7e_88c1_58fb_fe30
    ),
    stock_package!(
        "SH048",
        "Lanner",
        "integration/sh048-lanner/LANNER-STUDIO.json",
        0x3055_5234_66fe_7509
    ),
    stock_package!(
        "SH049",
        "Hyena",
        "integration/sh049-hyena/HYENA-STUDIO.json",
        0x9e1e_d894_aee8_e15d
    ),
    stock_package!(
        "SH050",
        "Yak",
        "integration/sh050-yak/YAK-STUDIO.json",
        0x7351_3510_2967_69e9
    ),
    stock_package!(
        "SH051",
        "Jackal",
        "integration/sh051-jackal/JACKAL-STUDIO.json",
        0x6ca4_5ddf_d1d7_2231
    ),
    stock_package!(
        "SH052",
        "Banteng",
        "integration/sh052-banteng/BANTENG-STUDIO.json",
        0x1aca_d5cc_9eaf_7610
    ),
    stock_package!(
        "SH053",
        "Caracal Scout",
        "integration/sh053-caracal-scout/CARACAL-SCOUT-STUDIO.json",
        0xe6a5_ce33_45de_3a30
    ),
    stock_package!(
        "SH054",
        "Hobby Fighter",
        "integration/sh054-hobby-fighter/HOBBY-FIGHTER-STUDIO.json",
        0x415b_5ee1_58af_22cd
    ),
    stock_package!(
        "SH055",
        "Condor",
        "integration/sh055-condor/CONDOR-STUDIO.json",
        0x6381_baf1_98ec_4a1f
    ),
    stock_package!(
        "SH056",
        "Aplomado Interceptor",
        "integration/sh056-aplomado-interceptor/APLOMADO-INTERCEPTOR-STUDIO.json",
        0xe90c_aa74_abfd_b501
    ),
    stock_package!(
        "SH057",
        "Falconet",
        "integration/sh057-falconet/FALCONET-STUDIO.json",
        0x9b2d_5ada_1eb9_7374
    ),
    stock_package!(
        "SH058",
        "Muskox",
        "integration/sh058-muskox/MUSKOX-STUDIO.json",
        0xe1ec_ad3b_644e_bb3d
    ),
    stock_package!(
        "SH059",
        "Barbary",
        "integration/sh059-barbary/BARBARY-STUDIO.json",
        0x07ba_a797_995b_3ed8
    ),
    stock_package!(
        "SH060",
        "Wombat",
        "integration/sh060-wombat/WOMBAT-STUDIO.json",
        0xe341_60a7_3c44_79f0
    ),
    stock_package!(
        "SH061",
        "Saiga",
        "integration/sh061-saiga/SAIGA-STUDIO.json",
        0xe099_121c_2673_bb02
    ),
    stock_package!(
        "SH062",
        "Moose Clipper",
        "integration/sh062-moose-clipper/MOOSE-CLIPPER-STUDIO.json",
        0xbd45_df1a_e94b_0861
    ),
    stock_package!(
        "SH063",
        "Seriema Courier",
        "integration/sh063-seriema-courier/SERIEMA-COURIER-STUDIO.json",
        0x4870_3225_5433_2199
    ),
    stock_package!(
        "SH064",
        "Arna Cutter",
        "integration/sh064-arna-cutter/ARNA-CUTTER-STUDIO.json",
        0x5e86_bbc7_340b_ce59
    ),
    stock_package!(
        "SH065",
        "Vulture Raider",
        "integration/sh065-vulture-raider/VULTURE-RAIDER-STUDIO.json",
        0xed14_2b3f_c558_8f3e
    ),
    stock_package!(
        "SH066",
        "Rabbit Explorer",
        "integration/sh066-rabbit-explorer/RABBIT-EXPLORER-STUDIO.json",
        0xe187_53ed_92e9_a9b4
    ),
    stock_package!(
        "SH067",
        "Rhinoceros Trader",
        "integration/sh067-rhinoceros-trader/RHINOCEROS-TRADER-STUDIO.json",
        0xdbe0_0910_1625_6a8f
    ),
    stock_package!(
        "SH068",
        "Badger",
        "integration/sh068-badger/BADGER-STUDIO.json",
        0x96f6_fae5_829e_7274
    ),
    stock_package!(
        "SH069",
        "Baza Fighter",
        "integration/sh069-baza-fighter/BAZA-FIGHTER-STUDIO.json",
        0x6792_feef_26de_7571
    ),
    stock_package!(
        "SH070",
        "Baza Mk II",
        "integration/sh070-baza-mk-ii/BAZA-MK-II-STUDIO.json",
        0xcc38_b57c_bd7a_aaee
    ),
    stock_package!(
        "SH071",
        "Griffon",
        "integration/sh071-griffon/GRIFFON-STUDIO.json",
        0x5cc3_7883_3c9e_2d84
    ),
    stock_package!(
        "SH072",
        "Griffon Mk II",
        "integration/sh072-griffon-mk-ii/GRIFFON-MK-II-STUDIO.json",
        0x4f50_51bc_d510_ec9e
    ),
    stock_package!(
        "SH073",
        "Griffon Spectre",
        "integration/sh073-griffon-spectre/GRIFFON-SPECTRE-STUDIO.json",
        0xf80f_0554_1e38_ec7e
    ),
    stock_package!(
        "SH074",
        "Dzo",
        "integration/sh074-dzo/DZO-STUDIO.json",
        0xb550_069d_57af_1c43
    ),
    stock_package!(
        "SH075",
        "Dzo Mk II",
        "integration/sh075-dzo-mk-ii/DZO-MK-II-STUDIO.json",
        0xe069_7e74_81f3_0b3a
    ),
    stock_package!(
        "SH076",
        "Hog",
        "integration/sh076-hog/HOG-STUDIO.json",
        0x7018_0451_efa5_4ce4
    ),
    stock_package!(
        "SH077",
        "Tamaraw",
        "integration/sh077-tamaraw/TAMARAW-STUDIO.json",
        0x09fb_db87_451c_03ec
    ),
    stock_package!(
        "SH078",
        "Oryx Voyager",
        "integration/sh078-oryx-voyager/ORYX-VOYAGER-STUDIO.json",
        0x613e_5338_6bbc_ee60
    ),
    stock_package!(
        "SH079",
        "Carabao Freighter",
        "integration/sh079-carabao-freighter/CARABAO-FREIGHTER-STUDIO.json",
        0x1325_166c_b510_d541
    ),
    stock_package!(
        "SH080",
        "Carabao Highliner",
        "integration/sh080-carabao-highliner/CARABAO-HIGHLINER-STUDIO.json",
        0xa46d_48a4_709f_dddc
    ),
    stock_package!(
        "SH081",
        "Jaguar",
        "integration/sh081-jaguar/JAGUAR-STUDIO.json",
        0xcfd2_50eb_de3f_33b5
    ),
    stock_package!(
        "SH082",
        "Cheetah",
        "integration/sh082-cheetah/CHEETAH-STUDIO.json",
        0xa699_cfb3_caf3_0b34
    ),
    stock_package!(
        "SH083",
        "Hare Explorer",
        "integration/sh083-hare-explorer/HARE-EXPLORER-STUDIO.json",
        0x1c6e_f49a_e3ad_b79e
    ),
    stock_package!(
        "SH084",
        "Llama",
        "integration/sh084-llama/LLAMA-STUDIO.json",
        0x97cd_de0d_df47_8f10
    ),
    stock_package!(
        "SH085",
        "Laggar",
        "integration/sh085-laggar/LAGGAR-STUDIO.json",
        0xab22_1cd2_128f_187d
    ),
    stock_package!(
        "SH086",
        "Alpaca",
        "integration/sh086-alpaca/ALPACA-STUDIO.json",
        0x9c33_4c7b_97fb_8728
    ),
    stock_package!(
        "SH087",
        "Elk",
        "integration/sh087-elk/ELK-STUDIO.json",
        0x7e1a_d35b_0e22_008f
    ),
    stock_package!(
        "SH088",
        "Springbok Starliner",
        "integration/sh088-springbok-starliner/SPRINGBOK-STARLINER-STUDIO.json",
        0x5483_af7e_126b_afca
    ),
    stock_package!(
        "SH089",
        "Antelope",
        "integration/sh089-antelope/ANTELOPE-STUDIO.json",
        0xcec1_6108_e8e7_5337
    ),
    stock_package!(
        "SH090",
        "Elephant",
        "integration/sh090-elephant/ELEPHANT-STUDIO.json",
        0x650b_5056_9d21_8f19
    ),
    stock_package!(
        "SH091",
        "Gopher",
        "integration/sh091-gopher/GOPHER-STUDIO.json",
        0x5cb3_a6e9_b960_cf9a
    ),
    stock_package!(
        "SH092",
        "Aurochs",
        "integration/sh092-aurochs/AUROCHS-STUDIO.json",
        0xc05c_6fdb_3696_ce74
    ),
    stock_package!(
        "SH093",
        "Giraffe Liner",
        "integration/sh093-giraffe-liner/GIRAFFE-LINER-STUDIO.json",
        0x4bf8_ee7a_34a4_c4c4
    ),
    stock_package!(
        "SH094",
        "Shikra",
        "integration/sh094-shikra/SHIKRA-STUDIO.json",
        0x5143_0e71_5404_a5f0
    ),
    stock_package!(
        "SH095",
        "Shikra Interdictor",
        "integration/sh095-shikra-interdictor/SHIKRA-INTERDICTOR-STUDIO.json",
        0x2ed8_67f0_46f4_4298
    ),
    stock_package!(
        "SH096",
        "Wisent",
        "integration/sh096-wisent/WISENT-STUDIO.json",
        0x547c_60dd_001d_dd4c
    ),
    stock_package!(
        "SH097",
        "Wisent Mk II",
        "integration/sh097-wisent-mk-ii/WISENT-MK-II-STUDIO.json",
        0xfcac_fcce_03d0_a4be
    ),
    stock_package!(
        "SH098",
        "Anoa",
        "integration/sh098-anoa/ANOA-STUDIO.json",
        0x90b3_dc52_75c4_7b5b
    ),
    stock_package!(
        "SH099",
        "Ox",
        "integration/sh099-ox/OX-STUDIO.json",
        0xe0be_46b0_9ab5_f467
    ),
    stock_package!(
        "SH100",
        "Ox Mk II",
        "integration/sh100-ox-mk-ii/OX-MK-II-STUDIO.json",
        0x4078_8977_0423_6730
    ),
    stock_package!(
        "SH101",
        "Cavy Racer",
        "integration/sh101-cavy-racer/CAVY-RACER-STUDIO.json",
        0x1474_312d_3f6b_cd46
    ),
    stock_package!(
        "SH102",
        "Dhole Haven",
        "integration/sh102-dhole-haven/SH102-STUDIO.json",
        0x7ed9_725c_342c_3827
    ),
    stock_package!(
        "SH103",
        "Redtail Mk III",
        "integration/sh103-redtail-mk-iii/REDTAIL-STUDIO.json",
        0xf779_f4eb_6b7e_b676
    ),
    stock_package!(
        "SH104",
        "Wildebeest",
        "integration/sh104-wildebeest/WILDEBEEST-STUDIO.json",
        0xb41c_978c_6fbe_b473
    ),
    stock_package!(
        "SH105",
        "Tapir Shuttle",
        "integration/sh105-tapir-shuttle/TAPIR-SHUTTLE-STUDIO.json",
        0xc2f0_788a_76e8_90ae
    ),
    stock_package!(
        "SH106",
        "Tapir Mk II",
        "integration/sh106-tapir-mk-ii/TAPIR-MK-II-STUDIO.json",
        0xf7dc_fb94_e468_042e
    ),
    stock_package!(
        "SH107",
        "Magpie",
        "integration/sh107-magpie/MAGPIE-STUDIO.json",
        0xe495_9d18_e239_9d2d
    ),
    stock_package!(
        "SH108",
        "Besra",
        "integration/sh108-besra/BESRA-STUDIO.json",
        0xd534_016b_efc4_950c
    ),
    stock_package!(
        "SH109",
        "Hippo",
        "integration/sh109-hippo/HIPPO-STUDIO.json",
        0x3147_a04e_8e5c_44cb
    ),
    stock_package!(
        "SH110",
        "Leopard Fighter",
        "integration/sh110-leopard-fighter/LEOPARD-FIGHTER-STUDIO.json",
        0x3ef3_4f5b_5419_3e7c
    ),
    stock_package!(
        "SH111",
        "Puma",
        "integration/sh111-puma/PUMA-STUDIO.json",
        0x6845_7ebb_7fbc_4cff
    ),
    stock_package!(
        "SH126",
        "Mangalica",
        "integration/sh126-mangalica/MANGALICA-STUDIO.json",
        0xa4a7_4b2f_13fd_bbe7
    ),
    stock_package!(
        "SH127",
        "Gaur Trader",
        "integration/sh127-gaur-trader/GAUR-TRADER-STUDIO.json",
        0xd33d_78f7_722a_2e07
    ),
    stock_package!(
        "SH128",
        "Boar Transport",
        "integration/sh128-boar-transport/BOAR-TRANSPORT-STUDIO.json",
        0x9222_272d_9757_ed8c
    ),
    stock_package!(
        "SH129",
        "Warthog Escort",
        "integration/sh129-warthog-escort/WARTHOG-ESCORT-STUDIO.json",
        0x221e_e806_2df4_0983
    ),
    stock_package!(
        "SH130",
        "Marmot Prospector",
        "integration/sh130-marmot-prospector/MARMOT-PROSPECTOR-STUDIO.json",
        0x785e_a4d7_3481_c244
    ),
    stock_package!(
        "SH131",
        "Warthog Light",
        "integration/sh131-warthog-light/WARTHOG-LIGHT-STUDIO.json",
        0xca1e_e154_ce4f_f020
    ),
    stock_package!(
        "SH132",
        "Warthog Freighter",
        "integration/sh132-warthog-freighter/WARTHOG-FREIGHTER-STUDIO.json",
        0x50e2_1062_a9a6_6baf
    ),
    stock_package!(
        "SH133",
        "Warthog Tanker",
        "integration/sh133-warthog-tanker/WARTHOG-TANKER-STUDIO.json",
        0x7df1_fcbc_a5ca_dc99
    ),
    stock_package!(
        "SH134",
        "Warthog Heavy",
        "integration/sh134-warthog-heavy/WARTHOG-HEAVY-STUDIO.json",
        0x5d54_67b6_0198_ae17
    ),
    stock_package!(
        "SH135",
        "Javelina",
        "integration/sh135-javelina/JAVELINA-STUDIO.json",
        0x3f92_0508_49a5_ebf9
    ),
    stock_package!(
        "SH136",
        "Falcon Mk I",
        "integration/sh136-falcon-mk-i/FALCON-MK-I-STUDIO.json",
        0x3292_078f_31cb_f2a2
    ),
    stock_package!(
        "SH137",
        "Falcon Mk II",
        "integration/sh137-falcon-mk-ii/FALCON-MK-II-STUDIO.json",
        0xeeff_6ac7_29e4_2d82
    ),
    stock_package!(
        "SH138",
        "Falcon Mk III",
        "integration/sh138-falcon-mk-iii/FALCON-MK-III-STUDIO.json",
        0xddda_d72d_1a73_6d81
    ),
    stock_package!(
        "SH139",
        "Falcon Mk IV",
        "integration/sh139-falcon-mk-iv/FALCON-MK-IV-STUDIO.json",
        0xbbe8_e16b_8358_f170
    ),
    stock_package!(
        "SH140",
        "Chimango",
        "integration/sh140-chimango/CHIMANGO-STUDIO.json",
        0xa02c_6b8a_4936_dbba
    ),
    stock_package!(
        "SH141",
        "Salamander Station",
        "integration/sh141-salamander-station/SALAMANDER-STUDIO.json",
        0x8049_66fb_edef_5404
    ),
    stock_package!(
        "SH142",
        "Buzzard Mk II",
        "integration/sh142-buzzard-mk-ii/BUZZARD-MK-II-STUDIO.json",
        0x9111_8763_ae0e_bc33
    ),
    stock_package!(
        "SH143",
        "Aardvark Miner",
        "integration/sh143-aardvark-miner/AARDVARK-MINER-STUDIO.json",
        0x4164_ddda_3d2f_aa22
    ),
    stock_package!(
        "SH144",
        "Razorback",
        "integration/sh144-razorback/RAZORBACK-STUDIO.json",
        0x9cb6_aa70_3a2e_e547
    ),
    stock_package!(
        "SH145",
        "Kestrel",
        "integration/sh145-kestrel/KESTREL-STUDIO.json",
        0x04c2_258f_545f_60fc
    ),
    stock_package!(
        "SH146",
        "Merlin",
        "integration/sh146-merlin/MERLIN-STUDIO.json",
        0x1d90_97a8_9888_c220
    ),
    stock_package!(
        "SH147",
        "Hawk",
        "integration/sh147-hawk/HAWK-STUDIO.json",
        0xf809_465b_66a0_c9eb
    ),
    stock_package!(
        "SH148",
        "Morepork",
        "integration/sh148-morepork/MOREPORK-STUDIO.json",
        0x069e_88c3_b1bc_5b28
    ),
    stock_package!(
        "SH149",
        "Owlet Mk II",
        "integration/sh149-owlet-mk-ii/OWLET-MK-II-STUDIO.json",
        0xb42b_65fd_d460_8589
    ),
    stock_package!(
        "SH150",
        "Reindeer Freighter",
        "integration/sh150-reindeer-freighter/REINDEER-FREIGHTER-STUDIO.json",
        0xf7c7_80a1_f084_4974
    ),
    stock_package!(
        "SH151",
        "Lynx Escort",
        "integration/sh151-lynx-escort/LYNX-ESCORT-STUDIO.json",
        0xeee6_b97f_3a18_c010
    ),
    stock_package!(
        "SH152",
        "Osprey Scout",
        "integration/sh152-osprey-scout/OSPREY-SCOUT-STUDIO.json",
        0x22b6_ac72_16a2_15f8
    ),
    stock_package!(
        "SH153",
        "Osprey Strike",
        "integration/sh153-osprey-strike/OSPREY-STRIKE-STUDIO.json",
        0x0688_d139_cabb_0612
    ),
    stock_package!(
        "SH154",
        "Osprey Patrol",
        "integration/sh154-osprey-patrol/OSPREY-PATROL-STUDIO.json",
        0xa33d_a9be_fdec_97f8
    ),
    stock_package!(
        "SH155",
        "Osprey Support",
        "integration/sh155-osprey-support/OSPREY-SUPPORT-STUDIO.json",
        0xbdde_60da_7833_232e
    ),
    stock_package!(
        "SH156",
        "Lion Bastion",
        "integration/sh156-lion-bastion/ORIGINAL-INSPECTION.json",
        0x473f_b0ee_ee99_d94f
    ),
    stock_package!(
        "SH157",
        "Wolf Scout",
        "integration/sh157-wolf-scout/WOLF-SCOUT-STUDIO.json",
        0xcb1b_346f_472c_f467
    ),
    stock_package!(
        "SH158",
        "Wolf Mk I",
        "integration/sh158-wolf-mk-i/WOLF-MK-I-STUDIO.json",
        0xc976_0500_1bab_390b
    ),
    stock_package!(
        "SH159",
        "Wolf Mk II",
        "integration/sh159-wolf-mk-ii/WOLF-MK-II-STUDIO.json",
        0xb9e4_d4c5_8de9_a409
    ),
    stock_package!(
        "SH160",
        "Wolf Cutter",
        "integration/sh160-wolf-cutter/WOLF-CUTTER-STUDIO.json",
        0xf35e_051d_e326_d11d
    ),
    stock_package!(
        "SH161",
        "Wolf Citadel",
        "integration/sh161-wolf-citadel/ORIGINAL-INSPECTION.json",
        0xf324_9afc_b1ab_990d
    ),
    stock_package!(
        "SH162",
        "Larvaal Probe",
        "integration/sh162-larvaal-probe/ORIGINAL-INSPECTION.json",
        0x6c30_5e1d_58a3_6823
    ),
    stock_package!(
        "SH163",
        "Lammergeier",
        "integration/sh163-lammergeier/LAMMERGEIER-STUDIO.json",
        0x87d4_fc04_8677_f022
    ),
    stock_package!(
        "SH164",
        "Toad Drug Factory",
        "integration/sh164-toad-drug-factory/ORIGINAL-INSPECTION.json",
        0xaa79_f5a6_4d7b_7c36
    ),
    stock_package!(
        "SH165",
        "Secretarybird",
        "integration/sh165-secretarybird/SECRETARYBIRD-STUDIO.json",
        0x8c0d_ca10_e085_3881
    ),
    stock_package!(
        "SH166",
        "Camel Rescue",
        "integration/sh166-camel-rescue/CAMEL-RESCUE-STUDIO.json",
        0x4f86_653e_c977_0217
    ),
    stock_package!(
        "SH167",
        "Secretarybird Survey",
        "integration/sh167-secretarybird-survey/SECRETARYBIRD-SURVEY-STUDIO.json",
        0x4af9_70fd_6120_949b
    ),
    stock_package!(
        "SH168",
        "Armadillo Miner",
        "integration/sh168-armadillo-miner/ARMADILLO-MINER-STUDIO.json",
        0x976c_ca02_a209_e46e
    ),
    stock_package!(
        "SH169",
        "Caracara Mk I",
        "integration/sh169-caracara-mk-i/CARACARA-MK-I-STUDIO.json",
        0x5d09_fa06_8cfe_b4ff
    ),
    stock_package!(
        "SH170",
        "Caracara Mk II",
        "integration/sh170-caracara-mk-ii/CARACARA-MK-II-STUDIO.json",
        0x9a15_9ab1_5b81_ad36
    ),
];
pub(crate) const STOCK_MODELS: [AvailableModel<'static>; DESCRIPTORS.len()] = {
    let mut models = [DESCRIPTORS[0].model; DESCRIPTORS.len()];
    let mut index = 0;
    while index < DESCRIPTORS.len() {
        models[index] = DESCRIPTORS[index].model;
        index += 1;
    }
    models
};

type StockCache = OnceLock<Result<AuthoredVisual, String>>;
static STOCK_CACHE: OnceLock<Vec<StockCache>> = OnceLock::new();

fn descriptor_for(model: &ModelPreview) -> Option<(usize, &'static StockDescriptor)> {
    DESCRIPTORS.iter().enumerate().find(|(_, descriptor)| {
        descriptor.model.object == model.object
            && descriptor.model.geometry_key == model.geometry_key
    })
}

pub(crate) fn stock_matches(model: &ModelPreview) -> bool {
    descriptor_for(model).is_some()
}

pub(crate) fn stock_visual_for(
    model: &ModelPreview,
) -> Result<Option<&'static AuthoredVisual>, String> {
    let Some((index, descriptor)) = descriptor_for(model) else {
        return Ok(None);
    };
    let cache =
        STOCK_CACHE.get_or_init(|| (0..DESCRIPTORS.len()).map(|_| OnceLock::new()).collect());
    match cache[index].get_or_init(|| load_stock(descriptor, descriptor.package)) {
        Ok(visual) => Ok(Some(visual)),
        Err(error) => Err(error.clone()),
    }
}

fn authenticated_package_bytes<'a>(
    descriptor: &StockDescriptor,
    bytes: &'a [u8],
) -> Result<&'a [u8], String> {
    if fingerprint(bytes) != descriptor.fnv {
        return Err(format!(
            "{} immutable stock package changed",
            descriptor.model.object
        ));
    }
    if let Some(expected) = descriptor.export_fnv {
        let export = bytes.strip_suffix(b"\n").ok_or_else(|| {
            format!(
                "{} qualified stock export projection missing",
                descriptor.model.object
            )
        })?;
        if fingerprint(export) != expected {
            return Err(format!(
                "{} qualified stock export changed",
                descriptor.model.object
            ));
        }
        return Ok(export);
    }
    Ok(bytes)
}

fn load_stock(descriptor: &StockDescriptor, bytes: &[u8]) -> Result<AuthoredVisual, String> {
    let package = HullPackage::from_json(authenticated_package_bytes(descriptor, bytes)?)
        .map_err(|error| error.to_string())?;
    if package.id() != descriptor.model.object || package.name() != descriptor.name {
        return Err(format!(
            "{} stock package identity changed",
            descriptor.model.object
        ));
    }
    // Same core preflight, pieces, clearance and material/UV encoder as the isolated Studio.
    package_presentation(&package).map(|(visual, _)| visual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docked_screens::{Orientation, Rect};

    fn ok<T, E: std::fmt::Debug>(value: Result<T, E>) -> T {
        value.unwrap_or_else(|error| panic!("{error:?}"))
    }

    fn descriptor(id: &str) -> &'static StockDescriptor {
        DESCRIPTORS
            .iter()
            .find(|entry| entry.model.object == id)
            .unwrap_or_else(|| panic!("missing {id}"))
    }
    fn load_sparrowhawk(bytes: &[u8]) -> Result<AuthoredVisual, String> {
        load_stock(descriptor("SH030"), bytes)
    }

    #[test]
    fn every_stock_descriptor_authenticates_its_own_source_and_real_preview() {
        let catalogue = ok(crate::docked_screens::Catalogue::bundled());
        assert_eq!(STOCK_MODELS.len(), 140);
        for held in [
            "SH112", "SH113", "SH114", "SH115", "SH116", "SH117", "SH118", "SH119", "SH120",
            "SH121", "SH122", "SH123", "SH124", "SH125",
        ] {
            assert!(
                !STOCK_MODELS.iter().any(|model| model.object == held),
                "{held}"
            );
        }
        let mut identities = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for entry in DESCRIPTORS {
            let id = entry.model.object;
            assert!(identities.insert(id), "duplicate stock identity {id}");
            assert!(
                keys.insert(entry.model.geometry_key),
                "duplicate stock geometry for {id}"
            );
            let catalogue_record = catalogue
                .object(id)
                .unwrap_or_else(|| panic!("missing catalogue identity {id}"));
            assert_eq!(catalogue_record.id, id);
            let raw = ok(authenticated_package_bytes(entry, entry.package));
            let package = ok(HullPackage::from_json(raw));
            assert_eq!(package.id(), id);
            assert_eq!(package.name(), entry.name);
            let preview = ModelPreview {
                object: id.into(),
                geometry_key: entry.model.geometry_key.into(),
                bounds: Rect::new(0., 0., 200., 200.),
                orientation: Orientation::default(),
            };
            let visual = stock_visual_for(&preview)
                .unwrap_or_else(|error| panic!("{id}: {error}"))
                .unwrap_or_else(|| panic!("missing {id} visual"));
            assert_eq!(
                visual.bytes().len(),
                package.detail.triangles.len() * 3 * 56,
                "{id}"
            );
            let mut crossed = preview;
            crossed.object = format!("LOCAL:{id}");
            assert!(ok(stock_visual_for(&crossed)).is_none());
        }
    }

    #[test]
    fn stock_sparrowhawk_package_binds_every_original_corner_and_own_support_group() {
        let package = ok(HullPackage::from_json(SPARROWHAWK_PACKAGE));
        let stock = ok(meridian_core::sparrowhawk::SparrowhawkHullSource::bundled());
        assert_eq!(ok(package.pieces()).as_slice(), stock.pieces().as_slice());
        assert!(package.engineering.is_none());
        let visual = ok(load_sparrowhawk(SPARROWHAWK_PACKAGE));
        let original = include_bytes!("../../../../assets/fleet/sh030/visual.bin");
        assert_eq!(&original[..8], b"SPRHVIZ1");
        assert_original_corners(&visual, original, [0., 1.35, 0.], 25.0, 9324, 1216, true);
        let mut changed = SPARROWHAWK_PACKAGE.to_vec();
        changed[0] ^= 1;
        assert!(load_sparrowhawk(&changed).is_err());
        assert!(
            load_sparrowhawk(include_bytes!(
                "../../../../assets/fleet/sh030/native-visual.bin"
            ))
            .is_err()
        );
    }

    #[test]
    fn stock_mule_preserves_the_original_flight_renderer_corners() {
        let entry = descriptor("SH001");
        let visual = ok(load_stock(entry, entry.package));
        let original = include_bytes!("../../../../assets/fleet/sh001/visual.bin");
        assert_eq!(&original[..8], b"MULEVIS1");
        // Original source bounds, with the same uniform metre scale used in flight.
        let scale = 40_000.0 / 3_411.0;
        let center = [
            0.0,
            (0.671 - 0.361726) * scale / 2.0,
            (1.702 - 1.709) * scale / 2.0,
        ];
        assert_original_corners(&visual, original, center, 40.0, 21_708, 0, true);
    }

    fn assert_original_corners(
        visual: &AuthoredVisual,
        original: &[u8],
        center: [f64; 3],
        extent: f64,
        corners: usize,
        unmapped_faces: usize,
        has_emitters: bool,
    ) {
        assert_eq!(visual.bytes().len(), corners * 56);
        assert_eq!(original.len(), 16 + visual.bytes().len());
        let number = |record: &[u8], offset: usize| {
            f32::from_le_bytes(
                record[offset..offset + 4]
                    .try_into()
                    .unwrap_or_else(|_| panic!("corner record")),
            )
        };
        let mut unmapped = 0;
        let mut emitters = 0;
        let (actual, actual_remainder) = visual.bytes().as_chunks::<56>();
        let (source, source_remainder) = original[16..].as_chunks::<56>();
        assert!(actual_remainder.is_empty() && source_remainder.is_empty());
        for (actual, source) in actual.iter().zip(source) {
            assert_eq!(
                &actual[24..56],
                &source[24..56],
                "original tint/alpha/UV/texture/emission changed"
            );
            for (axis, center) in center.into_iter().enumerate() {
                let expected = (f64::from(number(source, axis * 4)) - center) / extent * 32.0;
                assert!((f64::from(number(actual, axis * 4)) - expected).abs() < 4e-6);
                assert!(
                    (number(actual, 12 + axis * 4) - number(source, 12 + axis * 4)).abs() < 1e-6
                );
            }
            if actual[48..52] == u32::MAX.to_le_bytes() {
                unmapped += 1;
            }
            if actual[52..56] == 1u32.to_le_bytes() {
                emitters += 1;
            }
        }
        assert_eq!(unmapped, unmapped_faces * 3);
        assert_eq!(emitters > 0, has_emitters);
    }

    #[test]
    fn stock_kite_package_binds_every_original_corner_own_support_group_and_refuses_peer_payloads()
    {
        let package = ok(HullPackage::from_json(KITE_PACKAGE));
        let original = ok(meridian_core::kite_interceptor::KiteInterceptorHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        assert!(package.engineering.is_none());
        let kite = ok(load_stock(descriptor("SH031"), KITE_PACKAGE));
        let packed = include_bytes!("../../../../assets/fleet/sh031/visual.bin");
        assert_eq!(&packed[..8], b"KITEVIZ1");
        assert_original_corners(&kite, packed, [0.; 3], 39.0, 9324, 1216, true);
        assert!(load_stock(descriptor("SH031"), SPARROWHAWK_PACKAGE).is_err());
        assert!(load_stock(descriptor("SH030"), KITE_PACKAGE).is_err());
        assert!(
            load_stock(
                descriptor("SH031"),
                include_bytes!("../../../../assets/fleet/sh031/native-visual.bin")
            )
            .is_err()
        );
        let mut changed = KITE_PACKAGE.to_vec();
        changed[0] ^= 1;
        assert!(load_stock(descriptor("SH031"), &changed).is_err());
    }

    #[test]
    fn stock_serval_preserves_original_corners_and_refuses_crossed_packages() {
        let entry = descriptor("SH041");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 565867);
        let package = ok(HullPackage::from_json(export));
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 224);
        let packed = include_bytes!("../../../../assets/fleet/sh041/visual.bin");
        let visual = ok(load_stock(entry, entry.package));
        assert_original_corners(
            &visual,
            packed,
            [0.0, 1.317, -2.295],
            29.59,
            12708,
            1216,
            true,
        );
        let peer = descriptor("SH042");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH041", entry.model.geometry_key);
    }

    #[test]
    fn stock_vulture_mk_i_uses_qualified_proxy_and_all_original_detailed_corners() {
        let entry = descriptor("SH037");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 317443);
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.native.triangles.len(), 512);
        assert_eq!(package.native.vertices.len(), 272);
        assert_eq!(ok(package.pieces()).len(), 8);
        assert_eq!(package.engineering.map(|e| e.mass_kg), Some(51_330.0));
        let visual = ok(load_stock(entry, entry.package));
        let original = include_bytes!("../../../../assets/fleet/sh037/visual.bin");
        assert_original_corners(
            &visual,
            original,
            [0., 0.7855973813420621, -0.761047463175123],
            30.,
            24816,
            8272,
            true,
        );
        let peer = descriptor("SH065");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH037", entry.model.geometry_key);
    }

    #[test]
    fn stock_newt_preserves_the_two_glass_triangles_and_original_opaque_materials() {
        let entry = descriptor("SH040");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 17_869);
        let package = ok(HullPackage::from_json(export));
        let visual = ok(load_stock(entry, entry.package));
        assert_eq!(visual.bytes().len(), 416 * 3 * 56);
        let (faces, remainder) = visual.bytes().as_chunks::<{ 3 * 56 }>();
        assert!(remainder.is_empty());
        for (face, bytes) in faces.iter().enumerate() {
            let material = &package.materials[package.face_materials[face]];
            let glass = (38..40).contains(&face);
            assert_eq!(material.alpha, if glass { 64 } else { 255 });
            let (corners, remainder) = bytes.as_chunks::<56>();
            assert!(remainder.is_empty());
            for corner in corners {
                let [r, g, b] = material.rgb;
                for (channel, value) in [r, g, b, material.alpha].into_iter().enumerate() {
                    let start = 24 + 4 * channel;
                    assert_eq!(
                        corner[start..start + 4],
                        (f32::from(value) / 255.0).to_le_bytes()
                    );
                }
                assert_eq!(corner[48..52], u32::MAX.to_le_bytes());
            }
        }
        assert_stock_and_local("SH040", entry.model.geometry_key);
    }

    #[test]
    fn stock_zebu_preserves_original_corners_and_refuses_crossed_packages() {
        let entry = descriptor("SH036");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 443654);
        let package = ok(HullPackage::from_json(export));
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 192);
        let packed = include_bytes!("../../../../assets/fleet/sh036/visual.bin");
        let visual = ok(load_stock(entry, entry.package));
        assert_original_corners(
            &visual,
            packed,
            [0.0, 3.37, 2.205],
            46.59,
            10404,
            1216,
            true,
        );
        let peer = descriptor("SH042");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH036", entry.model.geometry_key);
    }

    #[test]
    fn stock_panther_scout_preserves_the_survey_variant_and_its_original_corner_artwork() {
        let entry = descriptor("SH033");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 695657);
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.name, "Panther Scout");
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 320);
        let visual = ok(load_stock(entry, entry.package));
        let packed = include_bytes!("../../../../assets/fleet/sh033/visual.bin");
        assert_original_corners(
            &visual,
            packed,
            [0.0, 0.68, -1.545],
            37.09,
            15636,
            1216,
            true,
        );
        let peer = descriptor("SH035");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH033", entry.model.geometry_key);
    }

    #[test]
    fn stock_panther_explorer_binds_original_corners_and_its_own_collision_pieces() {
        let entry = descriptor("SH032");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        assert_eq!(export.len(), 748824);
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.name, "Panther Explorer");
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 352);
        let original = ok(meridian_core::panther_explorer::PantherExplorerHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        let visual = ok(load_stock(entry, entry.package));
        let packed = include_bytes!("../../../../assets/fleet/sh032/visual.bin");
        assert_original_corners(
            &visual,
            packed,
            [0.0, 0.68, -1.545],
            37.09,
            16788,
            1240,
            true,
        );
        let peer = descriptor("SH035");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH032", entry.model.geometry_key);
    }

    #[test]
    fn stock_okapi_uses_original_corners_and_its_source_bound_pallet_supports() {
        let entry = descriptor("SH029");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.name, "Okapi");
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 120);
        let original = ok(meridian_core::okapi::OkapiHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        let packed = include_bytes!("../../../../assets/fleet/sh029/visual.bin");
        let visual = ok(load_stock(entry, entry.package));
        assert_original_corners(&visual, packed, [0.0, 0.7, -1.045], 34.09, 7128, 1216, true);
        let peer = descriptor("SH030");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH029", entry.model.geometry_key);
    }

    #[test]
    fn stock_ibex_uses_original_corners_and_its_source_bound_cargo_keels() {
        let entry = descriptor("SH027");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.name, "Ibex");
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 184);
        let original = ok(meridian_core::ibex::IbexHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        let packed = include_bytes!("../../../../assets/fleet/sh027/visual.bin");
        let visual = ok(load_stock(entry, entry.package));
        assert_original_corners(
            &visual,
            packed,
            [0.0, 0.06, -1.295],
            34.59,
            9324,
            1216,
            true,
        );
        let peer = descriptor("SH030");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH027", entry.model.geometry_key);
    }

    #[test]
    fn stock_harrier_uses_original_bare_hull_corners_and_source_bound_pod_supports() {
        let entry = descriptor("SH026");
        let export = ok(authenticated_package_bytes(entry, entry.package));
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package.name, "Harrier");
        assert!(package.engineering.is_none());
        assert_eq!(package.native.triangles.len(), 512);
        let original = ok(meridian_core::harrier::HarrierHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        let packed = include_bytes!("../../../../assets/fleet/sh026/visual.bin");
        let visual = ok(load_stock(entry, entry.package));
        assert_original_corners(
            &visual,
            packed,
            [
                -0.11690124045801475,
                -0.7527838740458019,
                0.17175572519083993,
            ],
            30.0,
            26652,
            200,
            false,
        );
        let peer = descriptor("SH030");
        assert!(load_stock(entry, peer.package).is_err());
        assert!(load_stock(peer, entry.package).is_err());
        assert_stock_and_local("SH026", entry.model.geometry_key);
    }

    #[test]
    fn stock_stag_binds_qualified_export_original_corners_own_pieces_and_refuses_peer_payloads() {
        let entry = descriptor("SH035");
        let export = ok(authenticated_package_bytes(entry, STAG_PACKAGE));
        assert_eq!(export.len(), 451470);
        assert_eq!(fingerprint(export), STAG_EXPORT_FNV);
        assert_eq!(
            export,
            STAG_PACKAGE
                .strip_suffix(b"\n")
                .unwrap_or_else(|| panic!("missing source LF"))
        );
        let package = ok(HullPackage::from_json(export));
        assert_eq!(package, ok(HullPackage::from_json(STAG_PACKAGE)));
        assert!(package.engineering.is_none());
        let original = ok(meridian_core::stag_liner::StagLinerHullSource::bundled());
        assert_eq!(
            ok(package.pieces()).as_slice(),
            original.pieces().as_slice()
        );
        let visual = ok(load_stock(entry, STAG_PACKAGE));
        let packed = include_bytes!("../../../../assets/fleet/sh035/visual.bin");
        assert_eq!(&packed[..8], b"STAGVIZ1");
        assert_original_corners(
            &visual,
            packed,
            [0., 4.25, -1.545],
            69.09,
            10476,
            1240,
            true,
        );
        for peer in ["SH030", "SH031"] {
            let d = descriptor(peer);
            assert!(load_stock(entry, d.package).is_err());
            assert!(load_stock(d, STAG_PACKAGE).is_err());
        }
        assert!(
            load_stock(
                entry,
                include_bytes!("../../../../assets/fleet/sh035/native-visual.bin")
            )
            .is_err()
        );
        assert!(
            load_stock(entry, export).is_err(),
            "raw source pin must hold even for raw export bytes"
        );
        let mut changed = STAG_PACKAGE.to_vec();
        changed[0] ^= 1;
        assert!(load_stock(entry, &changed).is_err());
    }

    #[test]
    fn stock_sparrowhawk_refuses_local_or_crossed_identity_and_geometry_key() {
        let mut stock = ModelPreview {
            object: "SH030".into(),
            geometry_key: SPARROWHAWK_GEOMETRY_KEY.into(),
            bounds: Rect::new(0., 0., 200., 200.),
            orientation: Orientation::default(),
        };
        assert!(ok(stock_visual_for(&stock)).is_some());
        stock.object = "LOCAL:SH030".into();
        assert!(ok(stock_visual_for(&stock)).is_none());
        stock.object = "SH030".into();
        stock.geometry_key = "assets/fleet/sh023/visual.bin".into();
        assert!(ok(stock_visual_for(&stock)).is_none());
        stock.object = "SH023".into();
        stock.geometry_key = SPARROWHAWK_GEOMETRY_KEY.into();
        assert!(ok(stock_visual_for(&stock)).is_none());
    }

    #[test]
    fn vulture_mk_ii_keeps_both_original_meshes_for_inspection() {
        let entry = descriptor("SH038");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(
            package.schema,
            meridian_core::hull_package::ARCHIVED_INSPECTION_SCHEMA
        );
        assert_eq!(package.detail.triangles.len(), 8_272);
        assert_eq!(package.native.triangles.len(), 3_016);
        assert!(package.pieces().is_err());
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn vulture_mk_iii_keeps_both_original_meshes_for_inspection() {
        let entry = descriptor("SH039");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(
            package.schema,
            meridian_core::hull_package::ARCHIVED_INSPECTION_SCHEMA
        );
        assert_eq!(package.detail.triangles.len(), 8_272);
        assert_eq!(package.native.triangles.len(), 3_016);
        assert!(package.pieces().is_err());
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn cheetah_stock_and_local_previews_use_the_qualified_package() {
        let entry = descriptor("SH082");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.detail.triangles.len(), 3_508);
        assert_eq!(package.native.triangles.len(), 512);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn redtail_mk_iii_stock_and_local_previews_use_the_qualified_package() {
        let entry = descriptor("SH103");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.detail.triangles.len(), 2_328);
        assert_eq!(package.native.triangles.len(), 140);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn besra_keeps_its_original_meshes_in_stock_and_local_inspection() {
        let entry = descriptor("SH108");
        let hull = ok(HullPackage::from_json(entry.package));
        assert_eq!(hull.detail.triangles.len(), 4_044);
        assert_eq!(hull.native.triangles.len(), 208);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn salamander_station_stock_and_local_preview_retain_the_source_geometry() {
        let entry = descriptor("SH141");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.schema, 1);
        assert_eq!(package.detail.triangles.len(), 6_252);
        assert_eq!(package.native.triangles.len(), 416);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn lion_bastion_stock_and_local_preview_retain_the_source_geometry() {
        let entry = descriptor("SH156");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.schema, 2);
        assert_eq!(package.detail.triangles.len(), 4_072);
        assert_eq!(package.native.triangles.len(), 904);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn wolf_citadel_stock_and_local_preview_retain_the_source_geometry() {
        let entry = descriptor("SH161");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.schema, 2);
        assert_eq!(package.detail.triangles.len(), 2_052);
        assert_eq!(package.native.triangles.len(), 788);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn larvaal_probe_stock_and_local_preview_retain_the_source_geometry() {
        let entry = descriptor("SH162");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.schema, 2);
        assert_eq!(package.detail.triangles.len(), 1_524);
        assert_eq!(package.native.triangles.len(), 596);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn toad_drug_factory_stock_and_local_preview_retain_the_source_geometry() {
        let entry = descriptor("SH164");
        let package = ok(HullPackage::from_json(entry.package));
        assert_eq!(package.schema, 2);
        assert_eq!(package.detail.triangles.len(), 4_108);
        assert_eq!(package.native.triangles.len(), 940);
        assert_stock_and_local(entry.model.object, entry.model.geometry_key);
    }

    #[test]
    fn stock_and_explicit_local_sparrowhawk_remain_independent_session_identities() {
        assert_stock_and_local("SH030", SPARROWHAWK_GEOMETRY_KEY);
    }

    #[test]
    fn stock_and_explicit_local_kite_remain_independent_and_peer_cache_never_crosses() {
        assert_stock_and_local("SH031", KITE_GEOMETRY_KEY);
        let make = |id: &str, key: &str| ModelPreview {
            object: id.into(),
            geometry_key: key.into(),
            bounds: Rect::new(0., 0., 200., 200.),
            orientation: Orientation::default(),
        };
        let sparrow = make("SH030", SPARROWHAWK_GEOMETRY_KEY);
        let kite = make("SH031", KITE_GEOMETRY_KEY);
        let a = ok(stock_visual_for(&sparrow)).unwrap_or_else(|| panic!("Sparrowhawk"));
        let b = ok(stock_visual_for(&kite)).unwrap_or_else(|| panic!("Kite"));
        assert_ne!(a.bytes(), b.bytes());
        assert!(std::ptr::eq(
            a,
            ok(stock_visual_for(&sparrow)).unwrap_or_else(|| panic!("Sparrowhawk return"))
        ));
        assert!(std::ptr::eq(
            b,
            ok(stock_visual_for(&kite)).unwrap_or_else(|| panic!("Kite return"))
        ));
        for crossed in [
            make("SH030", KITE_GEOMETRY_KEY),
            make("SH031", SPARROWHAWK_GEOMETRY_KEY),
            make("LOCAL:SH031", KITE_GEOMETRY_KEY),
        ] {
            assert!(ok(stock_visual_for(&crossed)).is_none());
        }
    }

    #[test]
    fn stock_and_explicit_local_stag_remain_independent_from_all_stock_peers() {
        assert_stock_and_local("SH035", STAG_GEOMETRY_KEY);
        let make = |id: &str, key: &str| ModelPreview {
            object: id.into(),
            geometry_key: key.into(),
            bounds: Rect::new(0., 0., 200., 200.),
            orientation: Orientation::default(),
        };
        let stag = make("SH035", STAG_GEOMETRY_KEY);
        let original = ok(stock_visual_for(&stag)).unwrap_or_else(|| panic!("Stag"));
        for (id, key) in [
            ("SH030", SPARROWHAWK_GEOMETRY_KEY),
            ("SH031", KITE_GEOMETRY_KEY),
        ] {
            let peer = make(id, key);
            assert_ne!(
                original.bytes(),
                ok(stock_visual_for(&peer))
                    .unwrap_or_else(|| panic!("peer"))
                    .bytes()
            );
            assert!(ok(stock_visual_for(&make("SH035", key))).is_none());
            assert!(ok(stock_visual_for(&make(id, STAG_GEOMETRY_KEY))).is_none());
            assert!(std::ptr::eq(
                original,
                ok(stock_visual_for(&stag)).unwrap_or_else(|| panic!("Stag return"))
            ));
        }
        assert!(ok(stock_visual_for(&make("LOCAL:SH035", STAG_GEOMETRY_KEY))).is_none());
    }

    fn assert_stock_and_local(id: &str, key: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join(key);
        assert!(
            super::super::AuthoredHulls::load(&[super::super::PackagePath::new(
                path.clone(),
                false
            )])
            .is_err()
        );
        let local = ok(super::super::AuthoredHulls::load(&[
            super::super::PackagePath::new(path, true),
        ]));
        let model_for = |id: &str| {
            let models = local.available_models();
            let selected = models
                .iter()
                .find(|model| model.object == id)
                .unwrap_or_else(|| panic!("missing {id}"));
            ModelPreview {
                object: id.into(),
                geometry_key: selected.geometry_key.into(),
                bounds: Rect::new(0., 0., 200., 200.),
                orientation: Orientation::default(),
            }
        };
        let stock = model_for(id);
        let isolated = model_for(&format!("LOCAL:{id}"));
        assert_ne!(stock.geometry_key, isolated.geometry_key);
        let original = ok(stock_visual_for(&stock)).unwrap_or_else(|| panic!("stock"));
        let inspection = local
            .visual_for(&isolated)
            .unwrap_or_else(|| panic!("local"));
        assert_eq!(original.bytes(), inspection.bytes());
        assert!(ok(stock_visual_for(&isolated)).is_none());
        assert!(local.visual_for(&stock).is_none());
    }
}
