use hterminal_core::{
    AppPaths, SavedPaneState, SavedSessionSnapshot, SavedTabState, TerminalProfile,
};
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

impl Rect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone)]
pub struct DividerInfo {
    pub path: Vec<bool>,
    pub direction: SplitDirection,
    pub rect: Rect,
    pub parent_rect: Rect,
}

pub struct Pane {
    pub id: u64,
    pub title: String,
    pub profile_id: String,
    pub shell_name: String,
    pub session: Arc<TerminalSession>,
    pub scroll_offset: usize,
    pub selection: Option<((usize, usize), (usize, usize))>,
    pub search_idx: usize,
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

    #[cfg(test)]
    pub fn collect_pane_ids(&self, out: &mut Vec<u64>) {
        match self {
            PaneNode::Leaf(p) => out.push(p.id),
            PaneNode::Split { first, second, .. } => {
                first.collect_pane_ids(out);
                second.collect_pane_ids(out);
            }
        }
    }

    pub fn layout(&self, area: Rect, out: &mut Vec<(u64, Rect)>, dividers: &mut Vec<DividerInfo>) {
        let mut path = Vec::new();
        self.layout_inner(area, &mut path, out, dividers);
    }

    fn layout_inner(
        &self,
        area: Rect,
        path: &mut Vec<bool>,
        out: &mut Vec<(u64, Rect)>,
        dividers: &mut Vec<DividerInfo>,
    ) {
        match self {
            PaneNode::Leaf(p) => out.push((p.id, area)),
            PaneNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let r = ratio.clamp(0.15, 0.85);
                let gap = 4.0;
                match direction {
                    SplitDirection::Vertical => {
                        let w1 = ((area.w - gap) * r).max(40.0);
                        let w2 = (area.w - gap - w1).max(40.0);
                        dividers.push(DividerInfo {
                            path: path.clone(),
                            direction: *direction,
                            rect: Rect {
                                x: area.x + w1,
                                y: area.y,
                                w: gap,
                                h: area.h,
                            },
                            parent_rect: area,
                        });
                        path.push(false);
                        first.layout_inner(
                            Rect {
                                x: area.x,
                                y: area.y,
                                w: w1,
                                h: area.h,
                            },
                            path,
                            out,
                            dividers,
                        );
                        path.pop();
                        path.push(true);
                        second.layout_inner(
                            Rect {
                                x: area.x + w1 + gap,
                                y: area.y,
                                w: w2,
                                h: area.h,
                            },
                            path,
                            out,
                            dividers,
                        );
                        path.pop();
                    }
                    SplitDirection::Horizontal => {
                        let h1 = ((area.h - gap) * r).max(40.0);
                        let h2 = (area.h - gap - h1).max(40.0);
                        dividers.push(DividerInfo {
                            path: path.clone(),
                            direction: *direction,
                            rect: Rect {
                                x: area.x,
                                y: area.y + h1,
                                w: area.w,
                                h: gap,
                            },
                            parent_rect: area,
                        });
                        path.push(false);
                        first.layout_inner(
                            Rect {
                                x: area.x,
                                y: area.y,
                                w: area.w,
                                h: h1,
                            },
                            path,
                            out,
                            dividers,
                        );
                        path.pop();
                        path.push(true);
                        second.layout_inner(
                            Rect {
                                x: area.x,
                                y: area.y + h1 + gap,
                                w: area.w,
                                h: h2,
                            },
                            path,
                            out,
                            dividers,
                        );
                        path.pop();
                    }
                }
            }
        }
    }

    pub fn set_ratio_at_path(&mut self, path: &[bool], new_ratio: f32) {
        if path.is_empty() {
            if let PaneNode::Split { ratio, .. } = self {
                *ratio = new_ratio.clamp(0.15, 0.85);
            }
            return;
        }
        if let PaneNode::Split { first, second, .. } = self {
            if path[0] {
                second.set_ratio_at_path(&path[1..], new_ratio);
            } else {
                first.set_ratio_at_path(&path[1..], new_ratio);
            }
        }
    }

    pub fn split_pane(
        &mut self,
        target_id: u64,
        direction: SplitDirection,
        new_pane: &mut Option<Pane>,
    ) -> bool {
        match self {
            PaneNode::Leaf(existing) if existing.id == target_id => {
                let Some(fresh) = new_pane.take() else {
                    return false;
                };
                let dummy = Pane {
                    id: 0,
                    title: String::new(),
                    profile_id: String::new(),
                    shell_name: String::new(),
                    session: Arc::clone(&existing.session),
                    scroll_offset: 0,
                    selection: None,
                    search_idx: 0,
                };
                let old_self = std::mem::replace(self, PaneNode::Leaf(dummy));
                *self = PaneNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(old_self),
                    second: Box::new(PaneNode::Leaf(fresh)),
                };
                true
            }
            PaneNode::Split { first, second, .. } => {
                first.split_pane(target_id, direction, new_pane)
                    || second.split_pane(target_id, direction, new_pane)
            }
            _ => false,
        }
    }

    pub fn close_pane(self, target_id: u64) -> Option<PaneNode> {
        match self {
            PaneNode::Leaf(p) => (p.id != target_id).then_some(PaneNode::Leaf(p)),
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

    pub fn to_saved_state(&self, fallback_profile: &str) -> SavedPaneState {
        match self {
            PaneNode::Leaf(p) => SavedPaneState {
                is_leaf: true,
                profile_id: if p.profile_id.is_empty() {
                    fallback_profile.to_string()
                } else {
                    p.profile_id.clone()
                },
                working_directory: p
                    .session
                    .current_working_dir()
                    .unwrap_or_else(|| AppPaths::default_home_dir().to_string_lossy().into_owned()),
                split_orientation: "Vertical".into(),
                split_ratio: 0.5,
                first_child: None,
                second_child: None,
            },
            PaneNode::Split {
                direction,
                ratio,
                first,
                second,
            } => SavedPaneState {
                is_leaf: false,
                profile_id: String::new(),
                working_directory: String::new(),
                split_orientation: match direction {
                    SplitDirection::Vertical => "Vertical".into(),
                    SplitDirection::Horizontal => "Horizontal".into(),
                },
                split_ratio: *ratio,
                first_child: Some(Box::new(first.to_saved_state(fallback_profile))),
                second_child: Some(Box::new(second.to_saved_state(fallback_profile))),
            },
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

    pub fn spawn_pane(
        &mut self,
        profile: Option<&TerminalProfile>,
        cwd_override: Option<&str>,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> Option<Pane> {
        let (profile_id, name, executable, arguments, working_dir, startup_cmd, env_vec) =
            if let Some(p) = profile {
                let cwd = cwd_override
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .or_else(|| {
                        (!p.working_directory.trim().is_empty())
                            .then(|| p.working_directory.clone())
                    });
                (
                    p.id.clone(),
                    p.name.clone(),
                    p.command_line.clone(),
                    p.arguments.clone(),
                    cwd,
                    p.startup_command.clone(),
                    p.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                )
            } else {
                let shell = default_shell();
                let cwd = cwd_override
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .or_else(|| {
                        std::env::current_dir()
                            .ok()
                            .map(|p| p.to_string_lossy().into_owned())
                    });
                (
                    shell.id,
                    shell.name,
                    shell.executable,
                    shell.arguments,
                    cwd,
                    None,
                    vec![],
                )
            };

        let session = TerminalSession::spawn(SessionConfig {
            executable,
            arguments,
            working_directory: working_dir,
            startup_command: startup_cmd,
            env: env_vec,
            cols: cols.max(10),
            rows: rows.max(4),
            scrollback_lines,
        })
        .ok()?;
        let id = self.alloc_id();
        Some(Pane {
            id,
            title: name.clone(),
            profile_id,
            shell_name: name,
            session: Arc::new(session),
            scroll_offset: 0,
            selection: None,
            search_idx: 0,
        })
    }

    pub fn new_tab_with_profile(
        &mut self,
        profile: Option<&TerminalProfile>,
        title_override: Option<String>,
        cwd_override: Option<&str>,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> bool {
        let Some(pane) = self.spawn_pane(profile, cwd_override, cols, rows, scrollback_lines)
        else {
            return false;
        };
        let pane_id = pane.id;
        let title = title_override.unwrap_or_else(|| pane.title.clone());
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
        profile: Option<&TerminalProfile>,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> bool {
        let inherited_cwd = self
            .active_pane()
            .and_then(|p| p.session.current_working_dir());
        let Some(pane) = self.spawn_pane(
            profile,
            inherited_cwd.as_deref(),
            cols,
            rows,
            scrollback_lines,
        ) else {
            return false;
        };
        let new_id = pane.id;
        let mut slot = Some(pane);
        if let Some(tab) = self.active_tab_mut() {
            let target = tab.active_pane_id;
            if tab.root.split_pane(target, direction, &mut slot) {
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

    pub fn close_other_tabs(&mut self, keep_idx: usize) {
        if keep_idx < self.tabs.len() {
            let kept = self.tabs.remove(keep_idx);
            self.tabs.clear();
            self.tabs.push(kept);
            self.active_tab = 0;
        }
    }

    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let item = self.tabs.remove(from);
        self.tabs.insert(to, item);
        if self.active_tab == from {
            self.active_tab = to;
        } else if from < self.active_tab && to >= self.active_tab {
            self.active_tab -= 1;
        } else if from > self.active_tab && to <= self.active_tab {
            self.active_tab += 1;
        }
    }

    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
        }
    }

    pub fn prev_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active_tab = (self.active_tab + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    pub fn any_dirty(&self) -> bool {
        self.tabs
            .get(self.active_tab)
            .map(|t| t.root.any_dirty())
            .unwrap_or(false)
    }

    pub fn to_session_snapshot(&self, fallback_profile: &str) -> SavedSessionSnapshot {
        let tabs = self
            .tabs
            .iter()
            .map(|t| SavedTabState {
                title: t.title.clone(),
                profile_id: t
                    .root
                    .find_pane(t.active_pane_id)
                    .map(|p| p.profile_id.clone())
                    .unwrap_or_else(|| fallback_profile.to_string()),
                working_directory: t
                    .root
                    .find_pane(t.active_pane_id)
                    .and_then(|p| p.session.current_working_dir())
                    .unwrap_or_default(),
                is_pinned: t.pinned,
                root_pane: Some(t.root.to_saved_state(fallback_profile)),
            })
            .collect();
        SavedSessionSnapshot {
            schema_version: 3,
            saved_at_utc: chrono::Utc::now().to_rfc3339(),
            active_tab_index: self.active_tab,
            tabs,
        }
    }

    pub fn restore_from_snapshot<F>(
        &mut self,
        snap: &SavedSessionSnapshot,
        resolve_profile: F,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> bool
    where
        F: Fn(&str) -> Option<TerminalProfile>,
    {
        for saved in &snap.tabs {
            let root = if let Some(ref saved_root) = saved.root_pane {
                self.build_node_from_saved(
                    saved_root,
                    &resolve_profile,
                    cols,
                    rows,
                    scrollback_lines,
                )
            } else {
                let prof = resolve_profile(&saved.profile_id);
                self.spawn_pane(
                    prof.as_ref(),
                    Some(&saved.working_directory),
                    cols,
                    rows,
                    scrollback_lines,
                )
                .map(PaneNode::Leaf)
            };
            if let Some(root_node) = root {
                let active_id = root_node.first_pane_id();
                let tab_id = self.alloc_id();
                self.tabs.push(Tab {
                    id: tab_id,
                    title: if saved.title.is_empty() {
                        "H-Terminal".into()
                    } else {
                        saved.title.clone()
                    },
                    pinned: saved.is_pinned,
                    root: root_node,
                    active_pane_id: active_id,
                });
            }
        }
        if self.tabs.is_empty() {
            return false;
        }
        self.active_tab = snap.active_tab_index.min(self.tabs.len() - 1);
        true
    }

    fn build_node_from_saved<F>(
        &mut self,
        saved: &SavedPaneState,
        resolve_profile: &F,
        cols: u16,
        rows: u16,
        scrollback_lines: usize,
    ) -> Option<PaneNode>
    where
        F: Fn(&str) -> Option<TerminalProfile>,
    {
        if saved.is_leaf || saved.first_child.is_none() || saved.second_child.is_none() {
            let prof = resolve_profile(&saved.profile_id);
            return self
                .spawn_pane(
                    prof.as_ref(),
                    Some(&saved.working_directory),
                    cols,
                    rows,
                    scrollback_lines,
                )
                .map(PaneNode::Leaf);
        }
        let first = self.build_node_from_saved(
            saved.first_child.as_ref()?,
            resolve_profile,
            cols,
            rows,
            scrollback_lines,
        )?;
        let second = self.build_node_from_saved(
            saved.second_child.as_ref()?,
            resolve_profile,
            cols,
            rows,
            scrollback_lines,
        )?;
        let direction = if saved.split_orientation.eq_ignore_ascii_case("Horizontal") {
            SplitDirection::Horizontal
        } else {
            SplitDirection::Vertical
        };
        Some(PaneNode::Split {
            direction,
            ratio: saved.split_ratio.clamp(0.15, 0.85),
            first: Box::new(first),
            second: Box::new(second),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_workspace() -> Workspace {
        Workspace::new()
    }

    #[test]
    fn rect_contains_bounds() {
        let r = Rect {
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 50.0,
        };
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(110.0, 70.0));
        assert!(!r.contains(9.9, 25.0));
        assert!(!r.contains(50.0, 70.1));
    }

    #[test]
    fn workspace_tab_and_split_snapshot_lifecycle() {
        let mut ws = test_workspace();
        let tmp_dir = std::env::temp_dir().to_string_lossy().into_owned();
        let prof = if cfg!(windows) {
            TerminalProfile {
                id: "cmd".into(),
                name: "Command Prompt".into(),
                command_line: "cmd.exe".into(),
                arguments: vec!["/K".into()],
                working_directory: tmp_dir.clone(),
                startup_command: None,
                env: std::collections::BTreeMap::new(),
                is_default: true,
            }
        } else {
            TerminalProfile {
                id: "sh".into(),
                name: "POSIX sh".into(),
                command_line: "/bin/sh".into(),
                arguments: vec!["-c".into(), "sleep 2".into()],
                working_directory: tmp_dir.clone(),
                startup_command: None,
                env: std::collections::BTreeMap::new(),
                is_default: true,
            }
        };
        let p1 = ws.new_tab_with_profile(Some(&prof), None, Some(&tmp_dir), 80, 24, 500);
        assert!(p1);
        let p2 = ws.new_tab_with_profile(Some(&prof), None, Some(&tmp_dir), 80, 24, 500);
        assert!(p2);
        assert_eq!(ws.tabs.len(), 2);

        ws.tabs[0].pinned = true;
        assert!(ws.tabs[0].pinned);
        ws.move_tab(0, 1);
        assert!(ws.tabs[1].pinned);

        assert!(ws.split_active(SplitDirection::Vertical, Some(&prof), 80, 24, 500));
        let mut rects = Vec::new();
        let mut dividers = Vec::new();
        let area = Rect {
            x: 0.0,
            y: 0.0,
            w: 800.0,
            h: 600.0,
        };
        if let Some(tab) = ws.active_tab() {
            tab.root.layout(area, &mut rects, &mut dividers);
        }
        assert_eq!(rects.len(), 2);
        assert_eq!(dividers.len(), 1);
        let div_path = dividers[0].path.clone();
        if let Some(tab) = ws.active_tab_mut() {
            tab.root.set_ratio_at_path(&div_path, 0.7);
        }
        let snap = ws.to_session_snapshot("sh");
        assert_eq!(snap.tabs.len(), 2);
        assert_eq!(snap.active_tab_index, 0);
        assert!(snap.tabs[0].root_pane.as_ref().is_some_and(|n| !n.is_leaf));

        ws.close_other_tabs(0);
        assert_eq!(ws.tabs.len(), 1);
        // Clean up child sessions deterministically.
        for tab in &ws.tabs {
            let mut ids = Vec::new();
            tab.root.collect_pane_ids(&mut ids);
            for id in ids {
                if let Some(pane) = tab.root.find_pane(id) {
                    pane.session.kill();
                }
            }
        }
    }
}
