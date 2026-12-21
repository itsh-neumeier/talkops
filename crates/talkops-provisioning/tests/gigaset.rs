//! Gigaset N670 IP PRO provisioning file (ADR 0054).
use std::{collections::BTreeMap, path::Path};
use talkops_provisioning::{
    PhoneCatalog, PhoneModel,
    gigaset::{Cell, DectSystem, Handset, HandsetPhonebook, HandsetPhonebooks, SyncAccount},
    model::{Account, AccountCodecs, PhoneSetup, Provisioning},
    parameters, vendors,
};

fn catalog() -> PhoneCatalog {
    PhoneCatalog::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets/phones"))
        .unwrap()
}
fn setup(model: &PhoneModel) -> PhoneSetup<'_> {
    PhoneSetup {
        name: "Office".into(),
        mac: "7c2f80000001".into(),
        model,
        accounts: vec![],
        keys: vec![],
        sip_host: "pbx.invalid".into(),
        sip_port: 5060,
        firmware_url: None,
        voicemail_code: "*97".into(),
        ringtone: None,
        wallpaper: None,
        phonebooks: vec![],
        dial_now: vec![],
        settings: vec![],
        provisioning: Default::default(),
        asset_base: "https://pbx.invalid/provisioning".into(),
    }
}
fn account(index: u16) -> Account {
    Account {
        index,
        label: format!("{index}"),
        display_name: format!("User {index} & <name>"),
        username: format!("user-{index}"),
        password: format!("secret-{index}&<x>"),
        codecs: AccountCodecs::Profiles,
    }
}
fn cell(n: u8, manager: bool) -> Cell {
    Cell {
        mac: format!("7c2f8000000{n}"),
        name: format!("Floor {n}"),
        manager,
        cluster: 1,
        sync_level: if manager { 1 } else { 2 },
        sync_lan_master: false,
        active: true,
    }
}
fn handset(index: u16, ipui: &str, register: bool) -> Handset {
    Handset {
        account_index: index,
        ipui: ipui.into(),
        access_code: "4711".into(),
        register,
        phonebook: HandsetPhonebook {
            name: String::new(),
            username: format!("hs-{ipui}"),
            password: format!("ldap-{index}"),
        },
    }
}
fn render(setup: &PhoneSetup<'_>, dect: Option<&DectSystem>) -> Result<String, String> {
    let provisioning = Provisioning {
        base_url: setup.asset_base.clone(),
        username: "prov-user".into(),
        password: "prov-secret".into(),
    };
    vendors::render(
        setup,
        &vendors::Common {
            provisioning: &provisioning,
            admin_password: "admin-secret",
            timezone: "Europe/Berlin",
            language: "de",
            ntp_server: "time.invalid",
            contacts: &[],
            directory_url: "https://pbx.invalid/provisioning/pb/7c2f80000001/key",
            cisco_locale: None,
            dect,
        },
        None,
        &BTreeMap::new(),
    )
    .map(|r| r.0)
}
fn params(body: &str) -> BTreeMap<String, String> {
    let doc = roxmltree::Document::parse(body).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name("param") && n.parent().unwrap().has_tag_name("nvm"))
        .map(|n| {
            (
                n.attribute("name").unwrap().to_owned(),
                n.attribute("value").unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn single_cell_file_has_provider_and_registered_handsets() {
    let catalog = catalog();
    let model = catalog.get("gigaset-n670").unwrap();
    assert_eq!(model.accounts, 20);
    assert_eq!(model.vendor, "gigaset");
    let mut s = setup(model);
    s.accounts = vec![account(1), account(2)];
    let dect = DectSystem {
        cells: vec![cell(1, true)],
        handsets: vec![
            handset(1, "029e74a599", true),
            // Removal request: no SIP account needed.
            handset(5, "02b6ec8aa5", false),
            // No enabled account in slot 3: the handset is left out.
            handset(3, "0200000003", true),
        ],
        sync_account: Some(SyncAccount {
            username: "dect-7c2f80000001".into(),
            password: "sync&secret".into(),
        }),
        registration_start: Some(1_797_600_000),
        internal_telephony: false,
        ..Default::default()
    };
    let body = render(&s, Some(&dect)).unwrap();
    let doc = roxmltree::Document::parse(&body).unwrap();
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "provisioning");
    assert_eq!(root.attribute("version"), Some("1.1"));
    assert_eq!(root.attribute("productID"), Some("e2"));
    let p = params(&body);
    assert_eq!(p["SipProvider.0.Domain"], "pbx.invalid");
    assert_eq!(p["SipProvider.0.ProxyServerPort"], "5060");
    assert_eq!(p["SipProvider.0.ActiveCodecs"], "9,8,0");
    assert_eq!(p["DmGlobal.0.TimeZone"], "Europe/Berlin");
    assert_eq!(p["DmGlobal.0.NtpServer"], "time.invalid");
    assert_eq!(
        p["Provisioning.global.ProvisioningServer"],
        "https://pbx.invalid/provisioning/"
    );
    // The base has separate fields for the credentials.
    assert_eq!(p["Security.global.HTTPAuthUsername"], "prov-user");
    assert_eq!(p["Security.global.HTTPAuthPassword"], "prov-secret");
    assert_eq!(p["SipAccount.029e74a599.AuthName"], "user-1");
    // XML escaping keeps special characters intact.
    assert_eq!(p["SipAccount.029e74a599.AuthPassword"], "secret-1&<x>");
    assert_eq!(p["SipAccount.029e74a599.DisplayName"], "User 1 & <name>");
    assert_eq!(p["SipAccount.029e74a599.VoiceMailMailbox"], "*97");
    assert_eq!(p["SipAccount.029e74a599.VoiceMailActive"], "1");
    assert_eq!(p["hs.029e74a599.ShowMissedNetAM"], "1");
    assert_eq!(p["SipProvider.0.MWISubscription"], "1");
    assert_eq!(p["hs.029e74a599.DECT_AC"], "4711");
    // The central phone book (number 30) has the contacts. The INT key opens
    // the online list of internal destinations (number 40).
    for (name, value) in [
        (
            "CentralBook.0.ServerURL",
            "https://pbx.invalid/provisioning/pb/7c2f80000001/key/phonebook.xml",
        ),
        ("CentralBook.0.Name", "Telefonbuch"),
        ("CentralBook.0.DownloadTime", "03:00"),
        ("CentralBook.0.MaxSearchResult", "99"),
        ("CentralBook.0.StartWithList", "1"),
        ("CentralBook.0.SortBy", "surname"),
        ("CentralBook.0.SearchAnywhereInName", "1"),
        ("Netdir.21.Activated", "1"),
        ("Netdir.1.Activated", "0"),
        ("Netdir.4.Activated", "1"),
        ("XMLDir.0.ProviderName", "Intern"),
        (
            "XMLDir.0.ServerURL",
            "https://pbx.invalid/provisioning/pb/7c2f80000001/key/i",
        ),
        ("hs.029e74a599.DirectAccessDir", "30"),
        ("hs.029e74a599.IntKeyDir", "40"),
        ("hs.029e74a599.AutoLookupDir", "30"),
    ] {
        assert_eq!(p[name], value, "{name}");
    }
    assert!(!body.contains("XMLDir.1."));
    assert!(!body.contains("trunk"));
    assert_eq!(p["hs.02b6ec8aa5.RegStatus"], "ToDeReg");
    assert!(!p.contains_key("SipAccount.02b6ec8aa5.AuthName"));
    assert!(!body.contains("0200000003"));
    let opers: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("oper"))
        .collect();
    let names: Vec<_> = opers.iter().map(|o| o.attribute("name").unwrap()).collect();
    // The registration window is the last entry of the file.
    assert_eq!(names, ["set_sip_acc", "add_hs", "update_dm"]);
    assert_eq!(opers[1].attribute("value"), Some("029e74a599"));
    let inner = |i: usize, name: &str| {
        opers[i]
            .children()
            .find(|n| n.attribute("name") == Some(name))
            .and_then(|n| n.attribute("value"))
            .unwrap()
    };
    assert_eq!(
        inner(0, "SystemSettings.global.UserName"),
        "dect-7c2f80000001"
    );
    assert_eq!(
        inner(0, "SystemSettings.global.AuthPassword"),
        "sync&secret"
    );
    assert_eq!(opers[2].attribute("value"), Some("local"));
    assert_eq!(inner(2, "RegStart"), "1797600000");
    assert_eq!(inner(2, "RegDuration"), "900");
    let last = opers[2]
        .parent()
        .unwrap()
        .children()
        .rfind(|n| n.is_element());
    assert_eq!(last, Some(opers[2]));
    assert_eq!(p["Provisioning.global.Period"], "86400");
    assert_eq!(p["SystemSettings.global.CheckSyncRebootEnabled"], "1");
    assert_eq!(p["Telephony.0.ToneScheme"], "Germany");
    assert_eq!(p["WebUI.1.Language"], "de-de");
    // One cell: no base station list.
    assert!(!body.contains("ConfirmedBaseStations"));
    assert!(!body.contains("<firmware>"));
    // The web admin password is not set.
    assert!(!body.contains("admin-secret"));
}

#[test]
fn separate_phone_books_use_ldap_with_a_login_for_each_handset() {
    let catalog = catalog();
    let mut s = setup(catalog.get("gigaset-n670").unwrap());
    s.accounts = (1..=12).map(account).collect();
    let mut dect = DectSystem {
        handsets: (1..=12)
            .map(|i| handset(i, &format!("02000000{i:02}"), true))
            .collect(),
        ..Default::default()
    };
    // Never used: LDAP settings that somebody made on the base stay.
    let body = render(&s, Some(&dect)).unwrap();
    assert!(!body.contains("LDAP"));
    assert!(!body.contains("Netdir.0."));

    dect.phonebooks = HandsetPhonebooks::Ldap { port: 10389 };
    dect.handsets[1].phonebook.name = "Familie Zweig".into();
    dect.handsets[2].phonebook.name = "Familie Zweig".into();
    dect.handsets[3].phonebook.name = "Büro & Lager".into();
    let p = params(&render(&s, Some(&dect)).unwrap());
    for (name, value) in [
        ("Netdir.21.Activated", "0"),
        ("Netdir.4.Activated", "1"),
        // Directory 1 has index 0, directories 2 to 10 have 7 to 15.
        ("Netdir.0.Activated", "1"),
        ("Netdir.7.Activated", "1"),
        ("Netdir.8.Activated", "1"),
        ("Netdir.9.Activated", "0"),
        ("Netdir.15.Activated", "0"),
        ("LDAPDir.0.DirName", "Telefonbuch"),
        ("LDAPDir.0.ServerURL", "pbx.invalid"),
        ("LDAPDir.0.ServerPort", "10389"),
        ("LDAPDir.0.BaseDN", "dc=talkops"),
        ("LDAPDir.1.DirName", "Familie Zweig"),
        ("LDAPDir.2.DirName", "Büro & Lager"),
        ("hs.0200000001.LDAPId", "0"),
        ("hs.0200000001.DirectAccessDir", "3"),
        ("hs.0200000001.IntKeyDir", "40"),
        ("hs.0200000001.AutoLookupDir", "10"),
        ("hs.0200000001.LDAPShowProviders", "0"),
        ("hs.0200000001.LDAPAuthType", "1"),
        ("hs.0200000001.LDAPUsername", "hs-0200000001"),
        ("hs.0200000001.LDAPPassword", "ldap-1"),
        ("hs.0200000002.LDAPId", "1"),
        ("hs.0200000002.AutoLookupDir", "11"),
        // The same name shares a directory, not the login.
        ("hs.0200000003.LDAPId", "1"),
        ("hs.0200000003.LDAPUsername", "hs-0200000003"),
        ("hs.0200000004.LDAPId", "2"),
    ] {
        assert_eq!(p[name], value, "{name}");
    }
    assert!(!p.contains_key("LDAPDir.3.DirName"));
    assert!(!p.contains_key("CentralBook.0.ServerURL"));

    // More names than directories: the last handsets get the default name.
    for (i, h) in dect.handsets.iter_mut().enumerate() {
        h.phonebook.name = format!("Book {i}");
    }
    let p = params(&render(&s, Some(&dect)).unwrap());
    assert_eq!(p["hs.0200000009.LDAPId"], "9");
    assert_eq!(p["hs.0200000010.LDAPId"], "0");
    assert_eq!(p["LDAPDir.0.DirName"], "Telefonbuch");

    // Switched off again: the central phone book returns.
    dect.phonebooks = HandsetPhonebooks::Off;
    let body = render(&s, Some(&dect)).unwrap();
    let p = params(&body);
    assert_eq!(p["Netdir.0.Activated"], "0");
    assert_eq!(p["Netdir.7.Activated"], "0");
    assert_eq!(p["Netdir.21.Activated"], "1");
    assert_eq!(p["hs.0200000001.LDAPId"], "255");
    assert_eq!(p["hs.0200000001.DirectAccessDir"], "30");
    assert!(!body.contains("LDAPPassword"));
}

#[test]
fn internal_telephony_gives_each_handset_a_separate_sip_account() {
    let catalog = catalog();
    let model = catalog.get("gigaset-n670").unwrap();
    let mut s = setup(model);
    s.accounts = vec![account(1), account(2)];
    let mut dect = DectSystem {
        cells: vec![cell(1, true)],
        handsets: vec![
            handset(1, "029e74a599", true),
            handset(2, "02b6ec8aa5", false),
        ],
        internal_telephony: true,
        ..Default::default()
    };
    let body = render(&s, Some(&dect)).unwrap();
    let p = params(&body);
    for (name, value) in [
        ("SipAccount.trunk_0000.TrunkName", "User 1 & <name>"),
        ("SipAccount.trunk_0000.AuthName", "user-1"),
        ("SipAccount.trunk_0000.AuthPassword", "secret-1&<x>"),
        ("SipAccount.trunk_0000.UserName", "user-1"),
        ("SipAccount.trunk_0000.DisplayName", "User 1 & <name>"),
        ("SipAccount.trunk_0000.ProviderId", "0"),
        ("SipAccount.trunk_0000.VoiceMailMailbox", "*97"),
        ("SipAccount.trunk_0000.VoiceMailActive", "1"),
        ("hs.029e74a599.DECT_AC", "4711"),
        ("hs.029e74a599.DirectAccessDir", "30"),
        ("hs.02b6ec8aa5.RegStatus", "ToDeReg"),
    ] {
        assert_eq!(p[name], value, "{name}");
    }
    // The base has no account in the handset data in this role.
    assert!(!body.contains("SipAccount.029e74a599"));
    // TalkOps never changes the role: the base would delete its settings.
    assert!(!body.contains("vdm.localpbx.mode"));
    let doc = roxmltree::Document::parse(&body).unwrap();
    let opers: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("oper"))
        .map(|n| (n.attribute("name").unwrap(), n.attribute("value").unwrap()))
        .collect();
    assert_eq!(
        opers,
        [
            ("add_trunk", "trunk_0000"),
            ("add_hs", "029e74a599"),
            ("delete_trunk", "trunk_0001"),
        ]
    );
    let inner = |oper: &str, name: &str| {
        doc.descendants()
            .find(|n| n.attribute("name") == Some(oper))
            .unwrap()
            .children()
            .find(|n| n.attribute("name") == Some(name))
            .and_then(|n| n.attribute("value"))
            .unwrap()
    };
    assert_eq!(inner("add_trunk", "SipAccount.VoiceMailMailbox"), "*97");
    assert_eq!(inner("add_trunk", "SipAccount.AuthName"), "user-1");
    assert_eq!(inner("add_hs", "hs.InternalNumber"), "11");
    assert_eq!(inner("add_hs", "TrunkAssignment.receive"), "trunk_0000");
    assert_eq!(inner("add_hs", "TrunkAssignment.send"), "trunk_0000");

    // Eight accounts and one base station are the limit of this role.
    dect.handsets.push(handset(9, "0200000009", true));
    assert!(render(&s, Some(&dect)).unwrap_err().contains("1 to 8"));
    dect.handsets.pop();
    dect.cells.push(cell(2, false));
    assert!(render(&s, Some(&dect)).is_err());
}

#[test]
fn mini_multicell_lists_every_base_station() {
    let catalog = catalog();
    let model = catalog.get("gigaset-n670").unwrap();
    let mut s = setup(model);
    s.firmware_url = Some("https://u:p@pbx.invalid/provisioning/firmware/1/N670_2.71.1.bin".into());
    let mut lan = cell(2, false);
    lan.sync_lan_master = true;
    lan.active = false;
    let dect = DectSystem {
        cells: vec![cell(1, true), lan, cell(3, false)],
        handsets: vec![],
        ..Default::default()
    };
    let body = render(&s, Some(&dect)).unwrap();
    let p = params(&body);
    assert_eq!(p["ConfirmedBaseStations.7C2F80000001.name"], "Floor 1");
    assert_eq!(p["ConfirmedBaseStations.7C2F80000001.ucSyncLevel"], "1");
    assert_eq!(p["ConfirmedBaseStations.7C2F80000002.bSyncLanMaster"], "1");
    assert_eq!(p["ConfirmedBaseStations.7C2F80000002.bActivateCell"], "0");
    assert_eq!(p["ConfirmedBaseStations.7C2F80000003.ucSyncLevel"], "2");
    // Every account uses the phone default codecs: no codec list.
    assert!(!p.contains_key("SipProvider.0.ActiveCodecs"));
    let doc = roxmltree::Document::parse(&body).unwrap();
    let file = doc.descendants().find(|n| n.has_tag_name("file")).unwrap();
    assert_eq!(file.attribute("version"), Some("2.71.1"));
}

#[test]
fn limits_are_enforced() {
    let catalog = catalog();
    let model = catalog.get("gigaset-n670").unwrap();
    let s = setup(model);
    let four = DectSystem {
        cells: (1..=4).map(|n| cell(n, n == 1)).collect(),
        handsets: vec![],
        ..Default::default()
    };
    assert!(render(&s, Some(&four)).unwrap_err().contains("at most 3"));
    let no_manager = DectSystem {
        cells: vec![cell(1, false), cell(2, false)],
        handsets: vec![],
        ..Default::default()
    };
    assert!(render(&s, Some(&no_manager)).is_err());
    let duplicate = DectSystem {
        cells: vec![],
        handsets: vec![
            handset(1, "029e74a599", true),
            handset(2, "029e74a599", true),
        ],
        ..Default::default()
    };
    assert!(render(&s, Some(&duplicate)).is_err());
    let bad_ipui = DectSystem {
        cells: vec![],
        handsets: vec![handset(1, "not-an-ipui", true)],
        ..Default::default()
    };
    assert!(render(&s, Some(&bad_ipui)).is_err());
    // Without DECT data the file still renders (no handsets yet).
    assert!(render(&s, None).is_ok());
}

#[test]
fn delivery_name_and_managed_fields() {
    let profile = vendors::profile("gigaset-n670").unwrap();
    assert_eq!(profile.dect_cells, 3);
    let artifact = &profile.artifacts[0];
    assert_eq!(
        vendors::delivery_filename(profile, artifact, "7c2f80000001"),
        "7c2f80000001.xml"
    );
    // The base can ask in upper case.
    assert!(vendors::artifact(profile, "7C2F80000001.xml", "7c2f80000001").is_some());
    assert!(vendors::artifact(profile, "provisioning.xml", "7c2f80000001").is_none());
    let catalog = catalog();
    let fields = parameters::schema(catalog.get("gigaset-n670").unwrap()).unwrap();
    assert!(fields.iter().all(|f| f.managed));
}
