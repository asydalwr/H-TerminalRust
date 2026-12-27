use hterminal_pty::{default_shell, SessionConfig, TerminalSession};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct Pane {
    pub id: u64,
    pub title: String,
    pub shell_name: String,
    pub session: Arc<TerminalSession>,
    pub scroll_offset: usize,
    pub selection: Option<((usize, usize), (usize, usize))>,
}

pub enum PaneNode {
    Leaf(Pane),
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    pub fn find_pane(&self, id: u64) -> Option<&Pane> {
        match self {
            PaneNode::Leaf(p) => (p.id == id).then_some(p),
            PaneNode::Split { first, second, .. } => {
                first.find_pane(id).or_else(|| second.find_pane(id))
            }
        }
    }

    pub fn find_pane_mut(&mut self, id: u64) -> Option<&mut Pane> {
        match self {
            PaneNode::Leaf(p) => (p.id == id).then_some(p),
            PaneNode::Split { first, second, .. } => {
                first.find_pane_mut(id).or_else(|| second.find_pane_mut(id))
            }
        }
    }

    pub fn first_pane_id(&self) -> u64 {
        match self {
            PaneNode::Leaf(p) => p.id,
            PaneNode::Split { first, .. } => first.first_pane_id(),
        }
    }

    pub fn layout(&self, area: Rect, out: &mut Vec<(u64, Rect)>, dividers: &mut Vec<Rect>) {
        match self {
            PaneNode::Leaf(p) => out.push((p.id, area)),
            PaneNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let r = ratio.clamp(0.15, 0.85);
                let gap = 2.0;
                match direction {
                    SplitDirection::Vertical => {
                        let w1 = ((area.w - gap) * r).max(40.0);
                        let w2 = (area.w - gap - w1).max(40.0);
                        dividers.push(Rect {
                            x: area.x + w1,
                            y: area.y,
                            w: gap,
                            h: area.h,
                        });
                        first.layout(
                            Rect {
                                x: area.x,
                                y: area.y,
                                w: w1,
                                h: area.h,
                            },
                            out,
                            dividers,
                        );
                        second.layout(
                            Rect {
                                x: area.x + w1 + gap,
                                y: area.y,
                                w: w2,
                                h: area.h,
                            },
                            out,
                            dividers,
                        );
                    }
                    SplitDirection::Horizontal => {
                        let h1 = ((area.h - gap) * r).max(40.0);
                        let h2 = (area.h - gap - h1).max(40.0);
                        dividers.push(Rect {
                            x: area.x,
                            y: area.y + h1,
                            w: area.w,
                            h: gap,
                        });
                        first.layout(
                            Rect {
                                x: area.x,
                                y: area.y,
                                w: area.w,
                                h: h1,
                            },
                            out,
                            dividers,
                        );
                        second.layout(
                            Rect {
                                x: area.x,
                                y: area.y + h1 + gap,
                                w: area.w,
                                h: h2,
                            },
                            out,
                            dividers,
                        );
                    }
                }
            }
        }
    }

    pub fn split_pane(&mut self, target_id: u64, direction: SplitDirection, new_pane: Pane) -> bool {
        match self {
            PaneNode::Leaf(existing) if existing.id == target_id => {
                let placeholder = Pane {
                    id: 0,
                    title: String::new(),
                    shell_name: String::new(),
                    session: Arc::clone(&existing.session),
                    scroll_offset: 0,
                    selection: None,
                };
                let old_self = std::mem::replace(self, PaneNode::Leaf(placeholder));
                *self = PaneNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(old_self),
                    second: Box::new(PaneNode::Leaf(new_pane)),
                };
                true
            }
            PaneNode::Split { first, second, .. } => {
                first.split_pane(target_id, direction, new_pane.clone_ref())
                    || second.split_pane(target_id, direction, new_pane)
            }
            _ => false,
        }
    }

    pub fn close_pane(self, target_id: u64) -> Option<PaneNode> {
        match self {
            PaneNode::Leaf(p) => {
                if p.id == target_id {
                    None
                } else {
                    Some(PaneNode::Leaf(p))
                }
            }
            PaneNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let f = first.close_pane(target_id);
                let s = second.close_pane(target_id);
                match (f, s) {
                    (Some(a), Some(b)) => Some(PaneNode::Split {
                        direction,
                        ratio,
                        first: Box::new(a),
                        second: Box::new(b),
                    }),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                }
            }
        }
    }

    pub fn any_dirty(&self) -> bool {
        match self {
            PaneNode::Leaf(p) => p.session.take_dirty(),
            PaneNode::Split { first, second, .. } => {
                let a = first.any_dirty();
                let b = second.any_dirty();
                a || b
            }
        }
    }
}

impl Pane {
    fn clone_ref(&self) -> Self {
        Self {
            id: self.id,
            title: self.title.clone(),
            shell_name: self.shell_name.clone(),
            session: Arc::clone(&self.session),
            scroll_offset: self.scroll_offset,
            selection: self.selection,
        }
    }
}

pub struct Tab {
    pub id: u64,
    pub title: String,
    pub pinned: bool,
    pub root: PaneNode,
    pub active_pane_id: u64,
}

pub struct Workspace {
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    next_id: u64,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active_tab: 0,
            next_id: 1,
        }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn spawn_pane(&mut self, cols: u16, rows: u16, scrollback_lines: usize) -> Option<Pane> {
        let shell = default_shell();
        let cwd = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let session = TerminalSession::spawn(SessionConfig {
            executable: shell.executable,
            arguments: shell.arguments,
            working_directory: cwd,
            env: vec![],
            cols: cols.max(20),
            rows: rows.max(5),
            scrollback_lines,
        })
        .ok()?;
        let id = self.alloc_id();
        Some(Pane {
            id,
            title: shell.name.clone(),
            shell_name: shell.name,
            session: Arc::new(session),
            scroll_offset: 0,
            selection: None,
        })
    }

    pub fn new_tab(&mut self, cols: u16, rows: u16, scrollback_lines: usize) -> bool {
        let Some(pane) = self.spawn_pane(cols, rows, scrollback_lines) else {
            return false;
        };
        let pane_id = pane.id;
        let title = pane.title.clone();
        let tab_id = self.alloc_id();
        self.tabs.push(Tab {
            id: tab_id,
            title,
            pinned: false,
            root: PaneNode::Leaf(pane),
            active_pane_id: pane_id,
        });
        self.active_tab = self.tabs.len() - 1;
        true
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    pub fn active_pane(&self) -> Option<&Pane> {
        let tab = self.active_tab()?;
        tab.root.find_pane(tab.active_pane_id)
    }

    pub fn active_pane_mut(&mut self) -> Option<&mut Pane> {
        let tab = self.active_tab_mut()?;
        let id = tab.active_pane_id;
        tab.root.find_pane_mut(id)
    }

    pub fn split_active(
        &mut self,
        direction: SplitDirection,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> bool {
        let Some(new_pane) = self.spawn_pane(cols, rows, scrollback_lines) else {
            return false;
        };
        let new_id = new_pane.id;
        if let Some(tab) = self.active_tab_mut() {
            let target = tab.active_pane_id;
            if tab.root.split_pane(target, direction, new_pane) {
                tab.active_pane_id = new_id;
                return true;
            }
        }
        false
    }

    pub fn close_active_pane(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        let idx = self.active_tab;
        let target = self.tabs[idx].active_pane_id;
        let tab = self.tabs.remove(idx);
        if let Some(new_root) = tab.root.close_pane(target) {
            let next_active = new_root.first_pane_id();
            self.tabs.insert(
                idx,
                Tab {
                    id: tab.id,
                    title: tab.title,
                    pinned: tab.pinned,
                    root: new_root,
                    active_pane_id: next_active,
                },
            );
            true
        } else {
            if self.active_tab >= self.tabs.len() && !self.tabs.is_empty() {
                self.active_tab = self.tabs.len() - 1;
            }
            !self.tabs.is_empty()
        }
    }

    pub fn close_tab(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active_tab >= self.tabs.len() && !self.tabs.is_empty() {
                self.active_tab = self.tabs.len() - 1;
            }
        }
        !self.tabs.is_empty()
    }

    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
        }
    }

    pub fn any_dirty(&self) -> bool {
        self.tabs
            .get(self.active_tab)
            .map(|t| t.root.any_dirty())
            .unwrap_or(false)
    }
}
