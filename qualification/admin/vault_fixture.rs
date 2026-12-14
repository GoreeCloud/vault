// SPDX-License-Identifier: GPL-3.0-only
//! Isolated Vault synthetic consumer test for the pinned shared Slint component.
use crate::{admin_inventory, validate_availability_copy};
use i_slint_backend_testing::ElementHandle;
use slint::platform::WindowEvent;

slint::slint! {
    #[edition = "1.19"]
    import { Palette } from "std-widgets.slint";
    import { GoreeUnavailableAction } from "../ui/GoreeUnavailableAction.slint";
    export component VaultAdminFixture inherits Window {
        width: 480px;
        height: 560px;
        in property <string> report: "";
        pure callback validate-copy(string, string, string) -> bool;
        out property <bool> feedback-visible: unavailable.feedback-visible;
        out property <bool> valid: unavailable.valid;
        VerticalLayout {
            padding: 16px;
            spacing: 12px;
            alignment: start;
            Text {
                text: @tr("Vault Admin");
                font-size: 24px;
                color: Palette.foreground;
                accessible-role: text;
                accessible-label: self.text;
            }
            Text {
                text: root.report == "" ? @tr("Synthetic report unavailable.") : root.report;
                color: Palette.foreground;
                wrap: word-wrap;
                accessible-role: text;
                accessible-label: self.text;
            }
            unavailable := GoreeUnavailableAction {
                availability-state: "unavailable";
                feature-label: @tr("Credential changes");
                status-label: @tr("Unavailable");
                explanation: @tr("Live credential operations are not enabled.");
                validate-copy(feature, status, explanation) => {
                    return root.validate-copy(feature, status, explanation);
                }
            }
        }
    }
}

#[test]
fn native_admin_preview_and_unavailable_feedback() {
    use admin_inventory::{Health, Readiness, ServiceClass, SyntheticEntry, render_preview};

    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let ui = VaultAdminFixture::new().unwrap();
    assert!(!ui.get_valid());
    ui.on_validate_copy(|feature, status, explanation| {
        validate_availability_copy(feature.as_str(), status.as_str(), explanation.as_str())
    });
    // Recreate after binding if derived copy was read before validation.
    let ui = {
        let fresh = VaultAdminFixture::new().unwrap();
        fresh.on_validate_copy(|feature, status, explanation| {
            validate_availability_copy(feature.as_str(), status.as_str(), explanation.as_str())
        });
        fresh
    };
    let rows = [
        SyntheticEntry::new(
            1,
            ServiceClass::Identity,
            Readiness::NotEnrolled,
            Health::Unknown,
        )
        .unwrap(),
        SyntheticEntry::new(
            2,
            ServiceClass::Application,
            Readiness::SyntheticOnly,
            Health::Reviewed,
        )
        .unwrap(),
    ];
    ui.show().unwrap();
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Synthetic report unavailable.")
            .next()
            .is_some()
    );
    let report = render_preview(&rows).unwrap();
    ui.set_report(report.clone().into());
    assert!(
        ElementHandle::find_by_accessible_label(&ui, &report)
            .next()
            .is_some()
    );
    assert!(ui.get_valid());
    assert!(!ui.get_feedback_visible());
    let button = ElementHandle::find_by_accessible_label(&ui, "Credential changes · Unavailable")
        .next()
        .expect("native availability action");
    assert!(button.size().height >= 44.0 && button.size().width >= 44.0);
    button.invoke_accessible_default_action();
    assert!(ui.get_feedback_visible());
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Live credential operations are not enabled.")
            .next()
            .is_some()
    );
    assert_eq!(ui.get_report().as_str(), report);
    let image = ui.window().take_snapshot().unwrap();
    assert_eq!((image.width(), image.height()), (480, 560));
    let pixels = image.as_slice();
    assert!(pixels.iter().any(|pixel| *pixel != pixels[0]));
}
