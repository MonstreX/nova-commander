//! The info panel's page of the settings: FAR's "InfoPanel settings", the power status, the CD drive's
//! parameters and the formats of the computer's and the user's names.

use super::super::App;
use super::{Field, check};
use crate::lang::{Msg, msg};

/// FAR's `InfoPanelSettings`.
pub(super) fn info_panel() -> Vec<Field> {
    use crate::platform::system::{ComputerNameFormat, UserNameFormat};
    vec![
        check(
            msg!(ConfigInfoPanelShowPowerStatus, "Show &power status").text(),
            |app| app.info_sections().power,
            App::set_info_power,
        ),
        check(
            msg!(ConfigInfoPanelShowCDInfo, "Show &CD drive parameters").text(),
            |app| app.config.info_options.show_cd_info,
            |app, on| app.set_info_options(|options| options.show_cd_info = on),
        ),
        Field::Choice {
            label: msg!(ConfigInfoPanelCNTitle, "Computer &name format").text(),
            lines: |_| COMPUTER_NAMES.map(String::from).to_vec(),
            get: |app| {
                (ComputerNameFormat::ALL.iter())
                    .position(|format| *format == app.config.info_options.names.computer)
                    .unwrap_or(0)
            },
            set: |app, at| {
                let format = ComputerNameFormat::ALL.get(at).copied().unwrap_or_default();
                app.set_info_options(|options| options.names.computer = format);
            },
        },
        Field::Choice {
            label: msg!(ConfigInfoPanelUNTitle, "&User name format").text(),
            lines: |_| USER_NAMES.map(String::from).to_vec(),
            get: |app| {
                (UserNameFormat::ALL.iter())
                    .position(|format| *format == app.config.info_options.names.user)
                    .unwrap_or(0)
            },
            set: |app, at| {
                let format = UserNameFormat::ALL.get(at).copied().unwrap_or_default();
                app.set_info_options(|options| options.names.user = format);
            },
        },
    ]
}

/// FAR's `CNListItems`, in `ComputerNameFormat::ALL`'s order.
const COMPUTER_NAMES: [Msg; 8] = [
    msg!(ConfigInfoPanelCNNetBIOS, "NetBIOS"),
    msg!(ConfigInfoPanelCNDnsHostname, "DNS hostname"),
    msg!(ConfigInfoPanelCNDnsDomain, "DNS domain"),
    msg!(
        ConfigInfoPanelCNDnsFullyQualified,
        "DNS fully-qualified (FQDN)"
    ),
    msg!(ConfigInfoPanelCNPhysicalNetBIOS, "Physical NetBIOS"),
    msg!(
        ConfigInfoPanelCNPhysicalDnsHostname,
        "Physical DNS hostname"
    ),
    msg!(ConfigInfoPanelCNPhysicalDnsDomain, "Physical DNS domain"),
    msg!(
        ConfigInfoPanelCNPhysicalDnsFullyQualified,
        "Physical DNS fully-qualified (FQDN)"
    ),
];

/// FAR's `UNListItems`, in `UserNameFormat::ALL`'s order (its "Principial" spelt right).
const USER_NAMES: [Msg; 11] = [
    msg!(ConfigInfoPanelUNLogon, "Logon name"),
    msg!(
        ConfigInfoPanelUNFullyQualifiedDN,
        "Fully Qualified Domain Name (FQDN)"
    ),
    msg!(ConfigInfoPanelUNSamCompatible, "Sam Compatible"),
    msg!(ConfigInfoPanelUNDisplay, "Display Name"),
    msg!(ConfigInfoPanelUNUniqueId, "Unique Id"),
    msg!(ConfigInfoPanelUNCanonical, "Canonical Name"),
    msg!(ConfigUserPrincipalName, "User Principal Name"),
    msg!(ConfigInfoPanelUNServicePrincipal, "Service Principal"),
    msg!(ConfigInfoPanelUNDnsDomain, "DNS domain"),
    msg!(ConfigInfoPanelUNGivenName, "Given name"),
    msg!(ConfigInfoPanelUNSurname, "Surname"),
];

impl App {
    fn info_sections(&self) -> super::super::InfoSections {
        self.info_panel
            .as_ref()
            .map_or(self.remembered.info_sections, |info| info.sections)
    }

    /// Changed options: the info panel read again with them (FAR redraws it after the dialog).
    fn set_info_options(&mut self, change: impl FnOnce(&mut crate::vfs::local::InfoOptions)) {
        let before = self.config.info_options;
        change(&mut self.config.info_options);
        if self.config.info_options != before {
            self.reread_info_panel();
        }
    }

    fn set_info_power(&mut self, on: bool) {
        self.remembered.info_sections.power = on;
        if let Some(info) = &mut self.info_panel {
            info.sections.power = on;
        }
    }
}
