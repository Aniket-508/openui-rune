use crate::{HostEvent, Issue, Library, RenderSession, StreamId, kit, render};
use crate::{mount::Mount, view::Widgets};
use rune::{Cx, El};
use std::cell::OnceCell;

/// The low-level `render` API accepts a bare session. Attach the native state
/// on first draw only, so validation and history replay never create widgets.
#[derive(Default)]
pub(crate) struct NativeState(OnceCell<Box<Widgets>>);

impl NativeState {
    pub fn detach(&mut self) {
        if let Some(widgets) = self.0.get_mut() {
            widgets.open = None;
        }
    }

    pub fn sync(&mut self, mount: &Mount) {
        if let Some(widgets) = self.0.get_mut() {
            widgets.sync(mount);
        }
    }
}

impl RenderSession {
    pub(crate) fn widgets(&self) -> &Widgets {
        self.native.0.get_or_init(|| {
            let mut widgets = Box::<Widgets>::default();
            widgets.sync(&self.mount);
            widgets
        })
    }

    pub(crate) fn widgets_mut(&mut self) -> &mut Widgets {
        self.widgets();
        self.native.0.get_mut().expect("initialized above")
    }
}

/// State for one interactive reply. Keep it alive across Rune frames.
///
/// Methods that feed text return `true` while the reply is live: the call was
/// accepted and the reply was not cancelled (for example by the 1 MiB source
/// limit). A rejected or fatal call leaves details in [`Renderer::diagnostics`].
///
/// ```
/// use openui_rune::Renderer;
/// let mut ui = Renderer::default();
/// ui.begin();
/// assert!(ui.push("root = Stack([greeting])\n"));
/// assert!(ui.push("greeting = TextContent(\"Hello\")"));
/// assert!(ui.finish());
/// assert!(ui.diagnostics().is_empty());
/// ```
#[derive(Default)]
pub struct Renderer {
    session: RenderSession,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer")
            .field("phase", &self.session.phase())
            .field("source_len", &self.session.source().len())
            .field("diagnostics", &self.session.diagnostics().len())
            .finish_non_exhaustive()
    }
}

impl Renderer {
    /// Share a registered library across independent renderers by cloning it.
    pub fn new(library: Library) -> Self {
        Self {
            session: RenderSession::new(library),
        }
    }

    /// Load a complete response, discarding previous user state. Recoverable
    /// problems are reported through [`Renderer::diagnostics`].
    pub fn set_source(&mut self, source: &str) -> bool {
        self.session.replace(source)
    }

    /// Start a fresh response. For overlapping producers, use the returned id
    /// with `session_mut().push(id, delta)` and `session_mut().finish(id)`.
    pub fn begin(&mut self) -> StreamId {
        self.session.begin()
    }

    /// Append a decoded text delta from the current ordered stream. The UI
    /// re-renders the parsed prefix immediately; batch tokens once per frame.
    pub fn push(&mut self, delta: &str) -> bool {
        self.session.push(self.session.stream_id(), delta)
    }

    /// Append a frame's worth of ordered deltas, refreshing only once.
    pub fn push_many(&mut self, deltas: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
        self.session.push_many(self.session.stream_id(), deltas)
    }

    /// End the current stream. Queries run and buttons enable only after this.
    pub fn finish(&mut self) -> bool {
        self.session.finish(self.session.stream_id())
    }

    /// Abort the current stream. What was rendered stays visible but inert.
    pub fn cancel(&mut self) -> bool {
        self.session.cancel(self.session.stream_id())
    }

    /// Take the events produced since the last call: `@ToAssistant` messages,
    /// form submissions, URLs to open and custom actions. The host acts on them.
    pub fn drain_events(&mut self) -> Vec<HostEvent> {
        self.session.drain_events()
    }

    /// Parser, validation and runtime problems of the current reply.
    pub fn diagnostics(&self) -> &[Issue] {
        self.session.diagnostics()
    }

    /// The underlying session: runtime, state, stored messages and tools.
    pub fn session(&self) -> &RenderSession {
        &self.session
    }

    /// Access token-checked streaming, edits, history and host-authorized tools.
    pub fn session_mut(&mut self) -> &mut RenderSession {
        &mut self.session
    }

    /// Use directly as the view function in `AppSpec::new`.
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        Self::embed(self, cx, |s| s, |s| s)
    }

    /// Mount a reply stored in larger application state. The two accessors must
    /// always point to the same reply. For shared overlays or custom Kit themes
    /// use [`crate::render`] instead.
    pub fn embed<S: 'static>(
        state: &S,
        cx: &mut Cx<S>,
        read: impl Fn(&S) -> &Self + Copy + 'static,
        write: impl Fn(&mut S) -> &mut Self + Copy + 'static,
    ) -> El {
        let theme = crate::theme(cx.system_dark());
        let mut overlays = Vec::new();
        let content = render(
            state,
            &theme,
            &mut overlays,
            move |s| read(s).session(),
            move |s| write(s).session_mut(),
        );
        kit::root(content.w_full().fill(theme.c.page), overlays)
    }
}
