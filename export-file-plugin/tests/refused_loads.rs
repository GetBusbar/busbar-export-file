// SPDX-License-Identifier: Apache-2.0
//! The file door is refused, naming why, when it states another kind ABI or layout, or is loaded
//! as another kind: through the linked and the dropped-in loader.
use busbar_contract::abi::mechanism::rendering::{self, RENDERING_MAGIC};
use busbar_contract::abi::mechanism::KindCode;
use busbar_plugin_test::{
    rendering_of, Auth, Export, Hook, Host, Image, LoadError, Mutant, Plane, Refused, Secret,
    StoreV4, Transport,
};

mod support;
use support::cdylib as artifact;

/// The loader's refusal of `img`, opened as instance `export.file-red`.
macro_rules! refusal {
    ($img:expr) => {
        match Host::new(busbar_contract::services::test_caller_binding()).open(
            $img,
            "export.file-red",
            b"{}",
        ) {
            Err(Refused::Load(error)) => error,
            Err(other) => panic!("expected a refused load, got {other:?}"),
            Ok(_) => panic!("expected a refused load, but the image opened"),
        }
    };
}

#[test]
fn another_kind_abi_or_layout_is_refused() {
    let kind = KindCode::Export;
    let real = busbar_export_file::door().parts();
    assert_eq!(real.kind_abi, kind.abi_version());
    assert_eq!(real.layout, kind.layout_fingerprint());
    for abi in [real.kind_abi + 1, real.kind_abi.wrapping_sub(1)] {
        let error = refusal!(Image::<Export>::mutant(
            Mutant::of(busbar_export_file::door).kind_abi(abi)
        ));
        assert_eq!(
            error,
            LoadError::KindAbi {
                kind,
                door: abi,
                host: real.kind_abi
            }
        );
        assert!(error.to_string().contains("rebuild"));
        let mut statement = rendering_of(busbar_export_file::door).unwrap();
        let at = RENDERING_MAGIC.len() + 8;
        statement[at..at + 4].copy_from_slice(&abi.to_le_bytes());
        assert_eq!(
            refusal!(Image::<Export>::cdylib_stated(&artifact(), &statement)),
            LoadError::ManifestKindAbi {
                stated: abi,
                host: real.kind_abi
            }
        );
    }
    for layout in [real.layout ^ 1, 0] {
        let error = refusal!(Image::<Export>::mutant(
            Mutant::of(busbar_export_file::door).layout(layout)
        ));
        assert!(
            matches!(&error,LoadError::KindLayout {kind: named,stated,host,..} if *named==kind && *stated==layout && *host==real.layout)
        );
        assert!(error
            .to_string()
            .contains("rebuild against this busbar-contract"));
        assert_eq!(
            refusal!(Image::<Export>::mutant_as(
                Mutant::of(busbar_export_file::door).layout(layout),
                busbar_export_file::door
            )),
            error
        );
    }
}
#[test]
fn every_other_kind_refuses_the_file_door() {
    macro_rules! refuse {
        ($kind:ty, $code:expr) => {{
            let want = LoadError::ManifestKind {
                stated: KindCode::Export,
                want: $code,
            };
            assert_eq!(
                refusal!(Image::<$kind>::linked(busbar_export_file::door)),
                want
            );
            assert_eq!(
                refusal!(Image::<$kind>::cdylib(
                    "busbar_export_file_plugin",
                    busbar_export_file::door
                )),
                want
            );
        }};
    }
    refuse!(Auth, KindCode::Auth);
    refuse!(Hook, KindCode::Hook);
    refuse!(Plane, KindCode::Plane);
    refuse!(Secret, KindCode::Secret);
    refuse!(StoreV4, KindCode::Store);
    refuse!(Transport, KindCode::Transport);
}
#[test]
fn declared_needs_and_requested_profile_match() {
    let statement = rendering::read(&rendering_of(busbar_export_file::door).unwrap()).unwrap();
    assert!(statement.needs.is_empty());
    let declares: serde_json::Value = serde_json::from_str(busbar_export_file::DECLARES).unwrap();
    assert!(declares
        .get("needs")
        .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)));
    assert!(!(cfg!(debug_assertions) && std::env::var_os("BUSBAR_EXPECT_RELEASE").is_some()));
}
