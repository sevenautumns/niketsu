//! The help: every action the window offers, where it is offered, what it
//! does, and what triggers it besides its control. Nothing here is written
//! by hand: the rows and their inputs come from the table of
//! [`shortcuts`](crate::shortcuts), the words from the actions.
//!
//! The parts of the window are its tabs, down its left side; the one
//! picked shows its actions. A filter on top shows the actions of every
//! part that fit what is typed, each under the name of its part, as core
//! decides it (`help_fits`).

use iced::widget::{Button, Column, Container, Id, Row, Scrollable, Text, TextInput};
use iced::{Alignment, Element, Length, Task};
use niketsu_core::ui::{Action, Listed, TextField, Tone, help_fits, nothing_listed};

use crate::message::{Message, MessageHandler};
use crate::shortcuts::{Binding, Section};
use crate::styling::{self, space as gap, text_size, width};
use crate::view::ViewModel;
use crate::widget::hinted;

/// What stands between two inputs of a binding.
const INPUTS: &str = ", ";

/// The id of the field of the filter, which has the keyboard while the
/// help is open.
pub const FILTER: &str = "help_filter";

pub fn open_button() -> Element<'static, Message> {
    let button = Button::new(Action::OpenHelp.label())
        .on_press(Action::OpenHelp.into())
        .style(styling::plain);
    hinted(button, Action::OpenHelp)
}

/// Whether the help is open, the part of the window it shows, and what was
/// typed into its filter.
#[derive(Debug, Clone)]
pub struct HelpState {
    open: bool,
    section: Section,
    filter: String,
}

impl Default for HelpState {
    fn default() -> Self {
        Self {
            open: false,
            section: Section::ALL[0],
            filter: String::new(),
        }
    }
}

impl HelpState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the help on the part it showed last, with nothing typed, and
    /// the keyboard in its filter.
    pub fn open<T: Send + 'static>(&mut self) -> Task<T> {
        self.open = true;
        self.filter.clear();
        iced::widget::operation::focus(Id::new(FILTER))
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// The bindings of the help as it is: those of the picked part, or with
    /// something typed those of every part that fit it.
    fn shown(&self) -> Vec<(Section, Vec<&'static Binding>)> {
        let typed = !self.filter.trim().is_empty();
        let sections: &[Section] = match typed {
            true => Section::ALL,
            false => std::slice::from_ref(&self.section),
        };
        sections
            .iter()
            .map(|section| {
                let fits = section
                    .bindings()
                    .filter(|binding| {
                        help_fits(&self.filter, binding.action, &binding.input_names(INPUTS))
                    })
                    .collect();
                (*section, fits)
            })
            .filter(|(_, bindings): &(Section, Vec<_>)| !bindings.is_empty())
            .collect()
    }
}

/// A part of the window was picked among the tabs of the help. What was
/// typed into the filter goes, so that the part shows whole.
#[derive(Debug, Clone, Copy)]
pub struct HelpSection(pub Section);

impl MessageHandler for HelpSection {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.help.section = self.0;
        model.help.filter.clear();
        Task::none()
    }
}

/// Something was typed into the filter of the help.
#[derive(Debug, Clone)]
pub struct HelpFilter(pub String);

impl MessageHandler for HelpFilter {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.help.filter = self.0;
        Task::none()
    }
}

/// An action as the help lists it: its name, as its control says it, what
/// it does, and at the end of the row what else triggers it.
fn binding(binding: &Binding) -> Element<'static, Message> {
    let action = binding.action;
    Row::new()
        .push(Text::new(action.label()).width(width::LABEL))
        .push(
            Text::new(action.description())
                .style(styling::tone(Tone::Muted))
                .width(Length::Fill),
        )
        .push(Text::new(binding.input_names(INPUTS)).width(width::LABEL))
        .spacing(gap::M)
        .into()
}

/// A part of the window, and under its name what is offered there.
fn section(section: Section, bindings: Vec<&'static Binding>) -> Element<'static, Message> {
    let bindings = bindings.into_iter().map(binding);
    Column::new()
        .push(Text::new(section.title()).size(text_size::HEADING))
        .push(Column::with_children(bindings).spacing(gap::S))
        .spacing(gap::M)
        .into()
}

/// The parts of the window, one tab each; the one shown is picked. While
/// something is typed into the filter, none is: the help shows all parts.
fn tabs(state: &HelpState) -> Element<'static, Message> {
    let typed = !state.filter.trim().is_empty();
    let tab = |section: &Section| {
        let picked = !typed && *section == state.section;
        Button::new(Text::new(section.title()))
            .width(Length::Fill)
            .style(styling::list_row(picked))
            .on_press(HelpSection(*section).into())
            .into()
    };
    Column::with_children(Section::ALL.iter().map(tab))
        .spacing(gap::XS)
        .width(width::LABEL)
        .into()
}

pub fn view(state: &HelpState) -> Element<'_, Message> {
    let title = Row::new()
        .push(
            Text::new(Action::OpenHelp.title())
                .size(text_size::TITLE)
                .width(Length::Fill),
        )
        .push(hinted(
            Button::new(Action::Back.label())
                .style(styling::plain)
                .on_press(Action::Back.into()),
            Action::Back,
        ))
        .spacing(gap::S)
        .align_y(Alignment::Center);
    let filter = TextInput::new(TextField::HelpFilter.placeholder(), &state.filter)
        .id(Id::new(FILTER))
        .on_input(|typed| HelpFilter(typed).into());

    let shown = state.shown();
    let content: Element<'_, Message> = match shown.is_empty() {
        true => {
            let (note, tone) = nothing_listed(Listed::Found);
            Text::new(note).style(styling::tone(tone)).into()
        }
        false => Column::with_children(
            shown
                .into_iter()
                .map(|(part, bindings)| section(part, bindings)),
        )
        .spacing(gap::L)
        .width(Length::Fill)
        .into(),
    };
    let body = Row::new()
        .push(tabs(state))
        .push(
            Scrollable::new(content)
                .spacing(gap::S)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .spacing(gap::L);
    let help = Column::new()
        .push(title)
        .push(filter)
        .push(body)
        .spacing(gap::M)
        .padding(gap::M);

    Container::new(help)
        .style(styling::modal)
        .padding(gap::M)
        .height(Length::Fill)
        .into()
}
