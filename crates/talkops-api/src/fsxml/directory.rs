//! Directory: SIP users (one per device) for registration, call
//! authentication and `user/` bridging.

use talkops_core::extensions::DeviceAuth;

use super::{CONTEXT_INTERNAL, SIP_DOMAIN, XmlWriter, codecs, sanitize_value};

/// Renders one user. `password` is the decrypted SIP password.
pub fn render_user(device: &DeviceAuth, password: &str) -> String {
    let mut w = XmlWriter::document();
    w.open("section", &[("name", "directory")]);
    w.open("domain", &[("name", SIP_DOMAIN)]);
    w.open("params", &[]);
    // Bridge to every registered contact of the user (multiple registrations
    // of the same device, e.g. after IP changes, all ring).
    w.raw_param(
        "dial-string",
        "{^^:sip_invite_domain=${dialed_domain}:presence_id=${dialed_user}@${dialed_domain}}${sofia_contact(*/${dialed_user}@${dialed_domain})}",
    );
    w.close("params");
    w.open("user", &[("id", &device.sip_username)]);
    w.open("params", &[]);
    w.param("password", password);
    // Presence (BLF) is reported per extension number, not per device: busy
    // lamps watch "20", whichever of the extension's devices is in a call.
    let presence = format!("{}@{SIP_DOMAIN}", sanitize_value(&device.extension_number));
    // Calls to the device use its codec profile. This covers calls without
    // exported codec variables (queues, calls started over ESL). A dialplan
    // bridge sets the caller's exported variables on the new channel last,
    // so the dialplan also sets the profile per leg (`device_endpoint`).
    let profile = device.effective_codec_profile();
    let media = codecs::leg_media(profile)
        .map(|m| format!(";{}", m.joined(";")))
        .unwrap_or_default();
    w.raw_param(
        "dial-string",
        // `;` separates the variables: the jitter buffer value contains `:`.
        &format!("{{^^;sip_invite_domain=${{dialed_domain}};presence_id={presence}{media}}}${{sofia_contact(*/${{dialed_user}}@${{dialed_domain}})}}"),
    );
    w.close("params");
    w.open("variables", &[]);
    let vars = [
        ("user_context", CONTEXT_INTERNAL.to_owned()),
        (
            "effective_caller_id_name",
            sanitize_value(&device.display_name),
        ),
        (
            "effective_caller_id_number",
            device.extension_number.clone(),
        ),
        ("talkops_tenant_id", device.tenant_id.to_string()),
        ("talkops_extension_id", device.extension_id.to_string()),
        ("talkops_device_id", device.device_id.to_string()),
        (
            "presence_id",
            format!("{}@{SIP_DOMAIN}", sanitize_value(&device.extension_number)),
        ),
        // Calls from the device: the dialplan pins the caller's leg to it.
        ("talkops_codec_profile", profile.as_str().to_owned()),
        // Video codecs of the device on its calls (ADR 0028).
        (
            "talkops_video",
            device.effective_video().as_str().to_owned(),
        ),
    ];
    for (name, value) in &vars {
        w.empty("variable", &[("name", name), ("value", value)]);
    }
    w.close("variables");
    w.close("user");
    w.close("domain");
    w.close("section");
    w.finish()
}

/// Renders the SIP user of a DECT base. The base only registers with it, so
/// TalkOps can send `check-sync`. Its context has no dialplan: no calls.
pub fn render_base(user: &str, password: &str) -> String {
    let mut w = XmlWriter::document();
    w.open("section", &[("name", "directory")]);
    w.open("domain", &[("name", SIP_DOMAIN)]);
    w.open("user", &[("id", user)]);
    w.open("params", &[]);
    w.param("password", password);
    w.close("params");
    w.open("variables", &[]);
    w.empty(
        "variable",
        &[("name", "user_context"), ("value", "no-calls")],
    );
    w.close("variables");
    w.close("user");
    w.close("domain");
    w.close("section");
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use talkops_core::extensions::{CodecProfile, DeviceKind};
    use talkops_core::tenant::TenantId;
    use uuid::Uuid;

    fn device(kind: DeviceKind, codec_profile: Option<CodecProfile>) -> DeviceAuth {
        DeviceAuth {
            device_id: Uuid::from_u128(1),
            tenant_id: TenantId::DEFAULT,
            sip_username: "20-1".into(),
            sip_password_enc: String::new(),
            extension_id: Uuid::from_u128(2),
            extension_number: "20".into(),
            display_name: "Büro ${evil}".into(),
            kind,
            codec_profile,
            video: None,
        }
    }

    /// Value of a directory `param` or `variable`.
    fn value<'a>(doc: &'a roxmltree::Document<'_>, tag: &str, name: &str) -> Option<&'a str> {
        doc.descendants()
            .find(|n| n.has_tag_name(tag) && n.attribute("name") == Some(name))
            .and_then(|n| n.attribute("value"))
    }

    /// The dial-string of the user (not the domain default).
    fn user_dial_string(xml: &str) -> String {
        let doc = roxmltree::Document::parse(xml).unwrap();
        let user = doc.descendants().find(|n| n.has_tag_name("user")).unwrap();
        user.descendants()
            .find(|n| n.attribute("name") == Some("dial-string"))
            .and_then(|n| n.attribute("value"))
            .unwrap()
            .to_owned()
    }

    #[test]
    fn codec_profile_sets_the_device_leg() {
        let render = |kind, profile| render_user(&device(kind, profile), "pw");
        // Desk phones keep the system codecs.
        let xml = render(DeviceKind::Desk, None);
        assert!(!user_dial_string(&xml).contains("absolute_codec_string"));
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert_eq!(
            value(&doc, "variable", "talkops_codec_profile"),
            Some("standard")
        );

        // Wi-Fi handsets default to HD; `;` separates the variables because
        // the jitter buffer value contains `:`.
        let xml = render(DeviceKind::Wifi, None);
        assert_eq!(
            user_dial_string(&xml),
            "{^^;sip_invite_domain=${dialed_domain};presence_id=20@talkops.local;\
             absolute_codec_string=G722,PCMA,PCMU;jitterbuffer_msec=60:200;\
             rtp_jitter_buffer_during_bridge=true}\
             ${sofia_contact(*/${dialed_user}@${dialed_domain})}"
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert_eq!(value(&doc, "variable", "talkops_codec_profile"), Some("hd"));

        // A configured profile wins over the kind's default.
        let xml = render(DeviceKind::Wifi, Some(CodecProfile::Robust));
        assert!(
            user_dial_string(&xml).contains(";absolute_codec_string=iLBC@20i,iLBC@30i,PCMA,PCMU;")
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert_eq!(
            value(&doc, "variable", "talkops_codec_profile"),
            Some("robust")
        );
        let xml = render(DeviceKind::Wifi, Some(CodecProfile::Standard));
        assert!(!user_dial_string(&xml).contains("absolute_codec_string"));
    }

    #[test]
    fn renders_user_with_sanitized_name() {
        let device = device(DeviceKind::Desk, None);
        let xml = render_user(&device, "pw&1");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let user = doc.descendants().find(|n| n.has_tag_name("user")).unwrap();
        assert_eq!(user.attribute("id"), Some("20-1"));
        let var = |name: &str| {
            doc.descendants()
                .find(|n| n.has_tag_name("variable") && n.attribute("name") == Some(name))
                .and_then(|n| n.attribute("value"))
        };
        assert_eq!(var("effective_caller_id_name"), Some("Büro evil"));
        assert_eq!(var("user_context"), Some("internal"));
        let pw = doc
            .descendants()
            .find(|n| n.attribute("name") == Some("password"))
            .unwrap();
        assert_eq!(pw.attribute("value"), Some("pw&1"));
        assert!(xml.contains("${sofia_contact("));
        assert_eq!(var("presence_id"), Some("20@talkops.local"));
        assert!(
            xml.contains("presence_id=20@talkops.local}"),
            "user dial-string reports the extension"
        );
    }
}
