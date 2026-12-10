//! The display list of Settings > Multiview > Target Display. A stored display that is not connected now stays in the list as
//! "<name> (not connected)" and stays selected, so saving any other setting never replaces it with the first display found.

use crate::system::MonitorInfo;
use slint::SharedString;

/// The entries of the list and the index to select: `keep` (a connector or model name) when it is in the list or not
/// connected, else the first display.
pub(super) fn entries(mut monitors: Vec<MonitorInfo>, keep: &str) -> (Vec<MonitorInfo>, Vec<SharedString>, usize) {
    let found = (!keep.is_empty())
        .then(|| {
            monitors
                .iter()
                .position(|m| m.connector.eq_ignore_ascii_case(keep) || m.model.eq_ignore_ascii_case(keep))
        })
        .flatten();
    let mut options: Vec<SharedString> = monitors.iter().map(|m| m.display_name().into()).collect();
    let selected = match found {
        Some(index) => index,
        None if !keep.is_empty() => {
            options.push(format!("{keep} (not connected)").into());
            monitors.push(MonitorInfo {
                index: monitors.len(),
                connector: keep.to_owned(),
                model: String::new(),
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                refresh_rate: 0,
                is_primary: false,
            });
            monitors.len() - 1
        }
        None => 0,
    };
    if options.is_empty() {
        options.push("No displays detected".into());
    }
    (monitors, options, selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(index: usize, connector: &str) -> MonitorInfo {
        MonitorInfo {
            index,
            connector: connector.to_owned(),
            model: format!("Model {index}"),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            refresh_rate: 60,
            is_primary: index == 0,
        }
    }

    #[test]
    fn a_stored_display_that_is_not_connected_stays_selected() {
        let (list, options, selected) = entries(vec![monitor(0, "DP-1"), monitor(1, "HDMI-1")], "hdmi-1");
        assert_eq!((list.len(), selected), (2, 1));
        assert_eq!(options.len(), 2);

        let (list, options, selected) = entries(vec![monitor(0, "DP-1")], "HDMI-2");
        assert_eq!(selected, 1);
        assert_eq!(list[1].connector, "HDMI-2", "saving writes the stored display back");
        assert_eq!(options[1].as_str(), "HDMI-2 (not connected)");

        let (_, _, selected) = entries(vec![monitor(0, "DP-1")], "");
        assert_eq!(selected, 0, "nothing stored: the first display");

        let (list, options, selected) = entries(Vec::new(), "");
        assert_eq!((list.len(), selected), (0, 0));
        assert_eq!(options[0].as_str(), "No displays detected");
    }
}
