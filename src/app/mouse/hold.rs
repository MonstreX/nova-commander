//! A mouse button held over a panel's top or bottom, or on its scroll bar's arrow: the cursor goes on
//! moving at the keyboard's repeat rate (FAR's `while_mouse_button_pressed`), the right button
//! selecting what it passes.

use std::time::Instant;

use crate::app::console_input::Mouse;
use crate::app::{App, Side};
use crate::platform;

/// A button held over a panel's top (`step` -1) or bottom (+1): the cursor goes on moving.
#[derive(Debug)]
pub(in crate::app) struct Hold {
    side: Side,
    step: isize,
    /// The right button alone is held: the entries passed are selected as it decided.
    select: bool,
    /// Something was selected on the way: "selected first" sorts when the hold ends.
    selected: bool,
    next: Instant,
    /// Held on a scroll bar's arrow, not on the panel's top or bottom.
    bar: bool,
}

impl App {
    pub(in crate::app) fn start_holding(&mut self, side: Side, step: isize, mouse: &Mouse) {
        self.active = side;
        let tree = self.tree_side() == Some(side);
        let empty = match &self.tree_panel {
            Some(panel) if tree => panel.items.is_empty(),
            _ => self.panels[side.index()].entries.is_empty(),
        };
        if empty {
            return;
        }
        let select = mouse.buttons.right && !mouse.buttons.left;
        self.hold_step(side, step, select);
        let (delay, _) = platform::input::keyboard_repeat();
        self.mouse.hold = Some(Hold {
            side,
            step,
            select,
            selected: select,
            next: Instant::now() + delay,
            bar: false,
        });
    }

    /// The left button down on a scroll bar's arrow: Up or Down, then again while held there.
    pub(in crate::app) fn start_holding_bar(&mut self, side: Side, step: isize, mouse: &Mouse) {
        self.start_holding(side, step, mouse);
        if let Some(hold) = &mut self.mouse.hold {
            hold.bar = true;
            hold.select = false;
            hold.selected = false;
        }
    }

    /// One step of a hold; true when the cursor or a mark changed. FAR sorts "selected first" once,
    /// when the button is let go (`end_hold`).
    fn hold_step(&mut self, side: Side, step: isize, select: bool) -> bool {
        if self.tree_side() == Some(side) {
            return self.tree_hold_step(step);
        }
        let selecting = self.mouse.selecting;
        let panel = &mut self.panels[side.index()];
        let before = (panel.cursor, panel.current_selected());
        panel.move_cursor(step);
        if select {
            panel.set_current_selected(selecting);
        }
        before != (panel.cursor, panel.current_selected())
    }

    /// The hold is over: what it selected is sorted in. True when that changed the screen.
    pub(in crate::app) fn end_hold(&mut self) -> bool {
        let Some(hold) = self.mouse.hold.take() else {
            return false;
        };
        if self.tree_side() == Some(hold.side) {
            self.tree_hold_ended();
            return true;
        }
        if hold.selected {
            self.panels[hold.side.index()].selection_changed();
        }
        hold.selected
    }

    /// The button held over a panel's edge: true while it stays there (FAR's `while_mouse_button_pressed`).
    pub(in crate::app) fn go_on_holding(&mut self, mouse: &Mouse) -> bool {
        let Some(hold) = &self.mouse.hold else {
            return false;
        };
        if hold.bar {
            let (side, step) = (hold.side, hold.step);
            if mouse.buttons.left && self.still_on_arrow(side, step, mouse) {
                return true;
            }
            self.end_hold();
            return false;
        }
        let Some(hold) = &mut self.mouse.hold else {
            return false;
        };
        let still = self.mouse.areas[hold.side.index()]
            .as_ref()
            .is_some_and(|area| {
                if hold.step < 0 {
                    mouse.row <= area.y + 1
                } else {
                    mouse.row + 2 >= area.bottom()
                }
            });
        if still {
            hold.select = mouse.buttons.right && !mouse.buttons.left;
            hold.selected |= hold.select;
            return true;
        }
        self.end_hold();
        false
    }

    /// The button held over an edge moves the cursor on at the keyboard's repeat rate.
    pub(in crate::app) fn pump_mouse_hold(&mut self) -> bool {
        let Some(hold) = &self.mouse.hold else {
            return false;
        };
        // Something came over the panels, or the panel went.
        if !self.mouse_on_panels() || self.mouse.areas[hold.side.index()].is_none() {
            return self.end_hold();
        }
        let now = Instant::now();
        if now < hold.next {
            return false;
        }
        let (side, step, select) = (hold.side, hold.step, hold.select);
        let changed = self.hold_step(side, step, select);
        let (_, interval) = platform::input::keyboard_repeat();
        if let Some(hold) = &mut self.mouse.hold {
            hold.next = now + interval;
        }
        changed
    }
}
