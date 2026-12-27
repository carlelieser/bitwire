//! What each key press stands for, depending on what the screen is doing.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::Mode;

/// What a key press asks for, before the screen decides what it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    PauseResume,
    Retry,
    Remove,
    ConfirmYes,
    ConfirmNo,
    StartFilter,
    FilterChar(char),
    FilterBackspace,
    FilterSubmit,
    CycleSort,
    Help,
    Dismiss,
    Quit,
    Interrupt,
    None,
}

/// The action a key press stands for in `mode`. A release stands for nothing;
/// `Ctrl-C` interrupts from any mode, `q` quits.
#[must_use]
pub fn action_of(key: &KeyEvent, mode: Mode) -> Action {
    if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
        return Action::None;
    }
    if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('c') {
        return Action::Interrupt;
    }
    match mode {
        Mode::Normal => normal(key),
        Mode::Filtering => filtering(key),
        Mode::Help => Action::Dismiss,
        Mode::Confirming => confirming(key),
    }
}

fn normal(key: &KeyEvent) -> Action {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Action::Up,
        KeyCode::Down | KeyCode::Char('j') => Action::Down,
        KeyCode::Char('p') => Action::PauseResume,
        KeyCode::Char('r') => Action::Retry,
        KeyCode::Char('d') => Action::Remove,
        KeyCode::Char('/') => Action::StartFilter,
        KeyCode::Char('s') => Action::CycleSort,
        KeyCode::Char('?') => Action::Help,
        KeyCode::Char('q') => Action::Quit,
        _ => Action::None,
    }
}

fn filtering(key: &KeyEvent) -> Action {
    match key.code {
        KeyCode::Char(c) => Action::FilterChar(c),
        KeyCode::Backspace => Action::FilterBackspace,
        KeyCode::Enter | KeyCode::Esc => Action::FilterSubmit,
        _ => Action::None,
    }
}

fn confirming(key: &KeyEvent) -> Action {
    match key.code {
        KeyCode::Char('y') | KeyCode::Char('Y') => Action::ConfirmYes,
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Enter | KeyCode::Esc => Action::ConfirmNo,
        _ => Action::None,
    }
}
