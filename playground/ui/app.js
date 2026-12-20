import examples from './examples.js';

const $ = selector => document.querySelector(selector);
const source = $('#source');
const highlight = $('#highlight');
const frame = $('iframe');
const stream = $('#stream');
const runtime = $('#runtime');
const events = $('#events');
const idle = events.textContent;
const drafts = new Map(Object.entries(examples));
let active;
let ready = false;
let replay;
let pending;

function send(type, text) {
  frame.contentWindow.postMessage({type, text}, location.origin);
}

// Tokenize for display only. All parsing and evaluation happens in Rust.
function paint(sent = source.value.length) {
  const fragment = document.createDocumentFragment();
  const pattern = /"(?:[^"\\\n]|\\.)*"|[@$]\w+|\b[A-Z]\w*(?=\()|\b(?:false|true|null|\d+(?:\.\d+)?)\b/g;
  const text = source.value.slice(0, sent);
  let cursor = 0;
  for (const match of text.matchAll(pattern)) {
    fragment.append(text.slice(cursor, match.index));
    const span = document.createElement('span');
    span.textContent = match[0];
    span.className = match[0][0] === '"' ? 'str' : /^[A-Z]/.test(match[0]) ? 'name' : 'value';
    fragment.append(span);
    cursor = match.index + match[0].length;
  }
  fragment.append(text.slice(cursor));
  const rest = document.createElement('span');
  rest.className = 'pending';
  rest.textContent = source.value.slice(sent) + '\n';
  fragment.append(rest);
  highlight.replaceChildren(fragment);
  highlight.scrollTop = source.scrollTop;
  $('#position').textContent = `${source.value.split('\n').length} lines`;
}

function diagnostics(issues) {
  $('#issues').hidden = issues.length === 0;
  $('#issues ul').replaceChildren(...issues.map(issue => {
    const li = document.createElement('li');
    li.textContent = [issue.statementId, issue.message, issue.hint].filter(Boolean).join(' · ');
    return li;
  }));
}

function interrupt() {
  clearTimeout(pending);
  clearInterval(replay);
  replay = undefined;
  stream.textContent = 'Replay stream';
  $('#progress').textContent = '';
  events.textContent = idle;
  // WASM sends changes only, including an empty list when the issue clears.
}

function render() {
  interrupt();
  paint();
  if (ready) send('replace', source.value);
}

function select(name) {
  active = name;
  for (const button of document.querySelectorAll('[data-demo]')) {
    button.setAttribute('aria-pressed', String(button.dataset.demo === active));
  }
  source.value = drafts.get(name);
  source.scrollTop = 0;
  render();
}

source.addEventListener('scroll', () => { highlight.scrollTop = source.scrollTop; });
source.addEventListener('input', () => {
  interrupt();
  drafts.set(active, source.value);
  paint();
  $('#progress').textContent = 'Editing…';
  pending = setTimeout(render, 200);
});
for (const button of document.querySelectorAll('[data-demo]')) {
  button.onclick = () => {
    select(button.dataset.demo);
    history.replaceState(null, '', `#${active}`);
  };
}
$('#reset').onclick = () => {
  drafts.set(active, examples[active]);
  select(active);
};
$('#copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText(source.value);
    $('#copy').textContent = 'Copied';
  } catch {
    source.select();
    $('#copy').textContent = 'Selected';
  }
  setTimeout(() => { $('#copy').textContent = 'Copy'; }, 1500);
};
stream.onclick = () => {
  if (replay !== undefined) return render();
  interrupt();
  const lines = source.value.match(/[^\n]*\n|[^\n]+$/g) || [''];
  let index = 0, sent = 0;
  source.scrollTop = 0;
  paint(0);
  stream.textContent = 'Skip to end';
  send('begin');
  replay = setInterval(() => {
    const chunk = lines[index++];
    send('push', chunk);
    sent += chunk.length;
    paint(sent);
    $('#progress').textContent = `Streaming ${index} / ${lines.length}`;
    if (index === lines.length) {
      clearInterval(replay);
      replay = undefined;
      send('finish');
      stream.textContent = 'Replay stream';
      $('#progress').textContent = 'Stream complete';
    }
  }, Math.max(35, Math.min(350, 3500 / lines.length)));
};

addEventListener('message', event => {
  if (event.source !== frame.contentWindow || event.origin !== location.origin) return;
  const {type, detail} = event.data;
  if (type === 'rune-ready' && !ready) {
    ready = true;
    runtime.textContent = 'Live';
    runtime.classList.add('ready');
    $('#loading').hidden = true;
    stream.disabled = false;
    render();
  } else if (type === 'rune-action') {
    events.textContent = JSON.stringify(detail, null, 2);
  } else if (type === 'rune-diagnostics') {
    diagnostics(detail);
  } else if (type === 'failed') {
    interrupt();
    ready = false;
    runtime.textContent = 'Renderer stopped';
    runtime.classList.remove('ready');
    stream.disabled = true;
    $('#loading').hidden = false;
    $('#loading').textContent = `Rune could not render this preview. ${detail}`;
  }
});

const hash = location.hash.slice(1);
select(drafts.has(hash) ? hash : 'insights');
source.disabled = false;
frame.src = '/playground/preview.html';
