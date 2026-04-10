//! Edit history — command pattern with undo/redo.

use super::DocumentSession;

const MAX_HISTORY: usize = 128;

#[derive(Debug, Clone)]
pub enum EditCommand {
    RotatePage { page: usize, delta: i32 },
    AddNote    { page: usize, rect: [f32;4], text: String },
    RemoveAnnotation { index: usize },
    NoOp,
}

impl EditCommand {
    pub fn apply(&self, s: &mut DocumentSession) -> Result<(), &'static str> {
        match self {
            Self::RotatePage{page,delta} => { s.rotate_page(*page, *delta); Ok(()) }
            Self::AddNote{page,rect,text} => { s.add_annotation(super::Annotation::note(*page,*rect,text)); Ok(()) }
            Self::RemoveAnnotation{index} => { if s.remove_annotation(*index){Ok(())}else{Err("out of range")} }
            Self::NoOp => Ok(()),
        }
    }
    pub fn unapply(&self, s: &mut DocumentSession) -> Result<(), &'static str> {
        match self {
            Self::RotatePage{page,delta} => { s.rotate_page(*page, -delta); Ok(()) }
            Self::AddNote{..} => { let last = s.annotations.len().saturating_sub(1); s.remove_annotation(last); Ok(()) }
            Self::RemoveAnnotation{..} => Ok(()), // full undo requires storing removed annotation
            Self::NoOp => Ok(()),
        }
    }
}

pub struct EditHistory {
    undo: Vec<EditCommand>,
    redo: Vec<EditCommand>,
}

impl EditHistory {
    pub fn new() -> Self { EditHistory { undo: Vec::new(), redo: Vec::new() } }
    pub fn push(&mut self, cmd: EditCommand) {
        self.redo.clear();
        self.undo.push(cmd);
        if self.undo.len() > MAX_HISTORY { self.undo.remove(0); }
    }
    pub fn undo(&mut self) -> Option<EditCommand> {
        let cmd = self.undo.pop()?;
        self.redo.push(cmd.clone());
        Some(cmd)
    }
    pub fn redo(&mut self) -> Option<EditCommand> {
        let cmd = self.redo.pop()?;
        self.undo.push(cmd.clone());
        Some(cmd)
    }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    pub fn depth(&self)    -> usize { self.undo.len() }
}

impl Default for EditHistory { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn push_undo_redo() {
        let mut h = EditHistory::new();
        h.push(EditCommand::NoOp);
        assert!(h.can_undo());
        assert!(!h.can_redo());
        h.undo();
        assert!(!h.can_undo());
        assert!(h.can_redo());
        h.redo();
        assert!(h.can_undo());
    }
    #[test] fn redo_cleared_on_push() {
        let mut h = EditHistory::new();
        h.push(EditCommand::NoOp);
        h.undo();
        assert!(h.can_redo());
        h.push(EditCommand::NoOp);
        assert!(!h.can_redo());
    }
}
