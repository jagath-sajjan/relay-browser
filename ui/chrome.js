'use strict';

const $ = id => document.getElementById(id);
const mac = document.documentElement.dataset.os === 'macos';
const post = (kind, data = {}) => window.ipc.postMessage(JSON.stringify({kind, ...data}));
const field = $('command');
const address = $('address');
let commands = [];
let selection = 0;
let matches = [];
let currentUrl = '';
let recording = false;
let progress = null;
let entries = [];
let pane = '';
let previous = '';
let fixed = null;
let measured = null;
let area;

function grain() {
  const tile = document.createElement('canvas');
  tile.width = tile.height = 96;
  const ctx = tile.getContext('2d');
  const pixels = ctx.createImageData(96, 96);
  for (let i = 0; i < pixels.data.length; i += 4) {
    const value = Math.random() < 0.5 ? 0 : 255;
    pixels.data.set([value, value, value, value ? 3 : 24], i);
  }
  ctx.putImageData(pixels, 0, 0);
  document.body.style.setProperty('--grain', 'url(' + tile.toDataURL() + ')');
}

function panel(name) {
  if ((name === 'commands' || name === 'viewport') && pane !== 'commands' && pane !== 'viewport') {
    previous = pane;
  }
  pane = name;
  $('drawer').hidden = !name;
  sessionTools();
  $('heading').textContent = name;
  $('event-toggle').setAttribute('aria-expanded', name === 'events');
  for (const item of document.querySelectorAll('aside > section')) item.hidden = item.id !== name;
  $('dimensions').setAttribute('aria-expanded', name === 'viewport');
  if (name === 'viewport') {
    const size = fixed || measured || area;
    $('width').value = size.width;
    $('height').value = size.height;
    ($('presets').querySelector('[aria-pressed="true"]') || $('presets').firstElementChild).focus();
  }
  $('palette').setAttribute('aria-expanded', name === 'commands');
  field.setAttribute('aria-expanded', name === 'commands');
  if (name === 'commands') renderMatches();
  if (name === 'events' && progress) {
    $('timeline').querySelector('[aria-current]')?.scrollIntoView({block: 'nearest'});
  }
}

function dismiss() {
  panel(pane === 'commands' || pane === 'viewport' ? previous : '');
  field.removeAttribute('aria-activedescendant');
}

function focus(target) {
  if (target === 'commands') {
    field.value = '';
    panel('commands');
    field.focus();
  } else if (target === 'viewport') {
    panel('viewport');
  } else if (target === 'address') {
    if (pane === 'commands') dismiss();
    address.focus();
    address.select();
  }
}

function execute(text) {
  if (pane === 'commands' || pane === 'viewport') dismiss();
  field.value = '';
  if (text === ':record') measure();
  post('command', {text});
}

function renderMatches() {
  const prefix = field.value.trimStart().replace(/^:/, '').split(/\s/)[0];
  matches = commands.filter(([name]) => name.startsWith(prefix));
  selection = 0;
  const items = matches.map(([name, help], index) => {
    const button = document.createElement('button');
    button.id = 'match' + index;
    button.setAttribute('role', 'option');
    button.setAttribute('aria-selected', index === selection);
    const label = document.createElement('span');
    const hint = document.createElement('small');
    label.textContent = ':' + name;
    hint.textContent = help;
    button.append(label, hint);
    button.onclick = () => execute(':' + name);
    return button;
  });
  $('matches').replaceChildren(...items);
  if (items.length) field.setAttribute('aria-activedescendant', 'match0');
  else field.removeAttribute('aria-activedescendant');
  const usage = {
    viewport: ':viewport 390x844 or :viewport fit',
    open: ':open localhost:3000',
    replay: ':replay 4175 or :replay localhost:4175'
  };
  $('commands').querySelector('p').textContent = items.length
    ? usage[prefix] || 'Tab to complete. Enter to run.' : 'No matching command';
}

$('terminal').onsubmit = event => {
  event.preventDefault();
  const input = field.value.trim().replace(/^:/, '');
  if (!input && pane !== 'commands') return focus('commands');
  execute(':' + (pane === 'commands' && matches.length && !input.includes(' ') ? matches[selection][0] : input));
};
field.oninput = () => {
  if (field.value.startsWith(':')) field.value = field.value.slice(1);
  panel('commands');
};
field.onkeydown = event => {
  if (pane !== 'commands' || !matches.length || event.isComposing) return;
  if (event.key === 'Tab' && !event.shiftKey && !field.value.includes(' ')) {
    event.preventDefault();
    field.value = matches[selection][0] + ' ';
    renderMatches();
  } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    event.preventDefault();
    $('match' + selection).setAttribute('aria-selected', false);
    selection = (selection + (event.key === 'ArrowUp' ? -1 : 1) + matches.length) % matches.length;
    const next = $('match' + selection);
    next.setAttribute('aria-selected', true);
    field.setAttribute('aria-activedescendant', next.id);
    next.scrollIntoView({block: 'nearest'});
  }
};

$('url-form').onsubmit = event => {
  event.preventDefault();
  if (address.value.trim()) {
    address.blur();
    execute(':open ' + address.value.trim());
  } else focus('address');
};
$('demo').onclick = () => execute(':demo');
$('open-session').onclick = $('import').onclick = () => execute(':import');
$('save').onclick = () => execute(':save');
$('replay').onclick = () => execute(':replay');
$('step').onclick = () => execute(':step');
$('pause').onclick = () => execute(':pause');
$('inspect').onclick = () => execute(':inspect');
$('open-local').onclick = () => focus('address');
$('palette').onclick = () => pane === 'commands' ? dismiss() : focus('commands');
$('dismiss').onclick = dismiss;
$('back').onclick = () => post('back');
$('forward').onclick = () => post('forward');
$('refresh').onclick = () => post('reload');
$('brand').onmousedown = event => { if (event.button === 0) post('drag'); };

document.addEventListener('keydown', event => {
  if (event.isComposing || $('preview').open) return;
  if (event.key === 'Escape') {
    address.value = currentUrl;
    field.value = '';
    dismiss();
    if (currentUrl) post('page');
    else focus('address');
    return;
  }
  if (event.key === ':' && event.target.tagName !== 'INPUT') {
    event.preventDefault();
    focus('commands');
  }
  if (!(mac ? event.metaKey : event.ctrlKey) || event.shiftKey || event.altKey) return;
  const handler = {
    k: () => focus('commands'), l: () => focus('address'), r: () => post('reload'),
    o: () => execute(':import'), s: () => execute(':save'), enter: () => execute(':step')
  }[event.key.toLowerCase()];
  if (handler) {
    event.preventDefault();
    handler();
  }
});

const formatSize = size => size.width + ' × ' + size.height;
function dimensions() {
  const size = currentUrl && measured || fixed || area;
  if (!size) return;
  const mismatch = fixed && (fixed.width !== size.width || fixed.height !== size.height);
  $('size').textContent = (mismatch ? '! ' : '') + formatSize(size);
  $('dimensions').classList.toggle('mismatch', !!mismatch);
  $('dimensions').title = mismatch ? 'Actual size differs from ' + formatSize(fixed) : 'Viewport in CSS pixels';
  $('dimensions').setAttribute('aria-description', $('size').textContent + ' CSS pixels');
}

function presets(list) {
  const buttons = [['Fit', null], ...list].map(([label, size]) => {
    const button = document.createElement('button');
    button.dataset.size = size ? formatSize(size) : 'fit';
    button.textContent = label;
    const meta = document.createElement('span');
    meta.textContent = size ? formatSize(size) : 'Window';
    button.append(meta);
    button.onclick = () => execute(':viewport ' + button.dataset.size);
    return button;
  });
  $('presets').replaceChildren(...buttons);
}

function resize({frame, zoom, fixed: target}) {
  fixed = target;
  Object.assign($('frame').style, {
    left: frame.x - 1 + 'px', top: frame.y - 1 + 'px',
    width: frame.width + 2 + 'px', height: frame.height + 2 + 'px'
  });
  for (const button of $('presets').children) {
    button.setAttribute('aria-pressed', button.dataset.size === (fixed ? formatSize(fixed) : 'fit'));
  }
  $('scale').textContent = fixed ? 'Fixed size · ' + Math.round(zoom * 100) + '% scale' : 'Follows the window';
  dimensions();
}

$('dimensions').onclick = () => pane === 'viewport' ? dismiss() : panel('viewport');
$('custom').onsubmit = event => {
  event.preventDefault();
  execute(':viewport ' + $('width').value + 'x' + $('height').value);
};

function sessionTools() {
  const active = !!progress || recording;
  $('session-tools').hidden = active || pane !== 'events';
  $('play-tools').hidden = $('play-state').hidden = !progress || pane !== 'events';
  $('replay').disabled = $('save').disabled = active || !entries.length;
  $('dimensions').disabled = active;
  address.disabled = $('go').disabled = !!progress;
  $('record').disabled = !active && !currentUrl;
  $('record-label').textContent = active ? 'Stop' : 'Record';
  $('record').classList.toggle('active', active);
  $('no-events').textContent = recording ? 'Listening for actions' : 'Start recording to capture actions.';
  if (progress) $('back').disabled = $('forward').disabled = $('refresh').disabled = true;
}

function markStep(index, label, active) {
  const row = $('timeline').children[index];
  if (!row) return;
  row.querySelector('time').textContent = label;
  if (active) {
    row.setAttribute('aria-current', 'step');
    row.scrollIntoView({block: 'nearest'});
  } else row.removeAttribute('aria-current');
}

function playback(next) {
  const before = progress;
  progress = next;
  if (!next) {
    $('timeline').replaceChildren(...entries.map(eventRow));
    sessionTools();
    return;
  }
  if (!before) panel('events');
  sessionTools();
  const {phase, completed, total, error} = next;
  const paused = phase === 'paused';
  const labels = {
    opening: 'Opening page', ready: 'Ready', paused: 'Paused', clicking: 'Clicking',
    navigating: 'Checking page', checking: 'Checking request', complete: 'Complete', failed: 'Failed'
  };
  const info = error
    ? (before?.phase === 'opening' ? 'Start failed' : 'Step ' + (completed + 1) + ' failed') + ' · ' + error
    : labels[phase] + ' · ' + completed + ' / ' + total;
  $('play-state').textContent = info;
  $('play-state').classList.toggle('failed', !!error);
  $('status').textContent = $('status').title = 'Replay · ' + info;
  $('status').classList.toggle('error', !!error);
  $('step').disabled = phase !== 'ready';
  $('pause').disabled = phase !== 'ready' && !paused;
  $('pause').textContent = paused ? 'Resume' : 'Pause';
  if (completed) markStep(completed - 1, 'Done', false);
  if (completed < total) markStep(completed, phase === 'ready' ? 'Next' : labels[phase], true);
}

function textNode(tag, label) {
  const node = document.createElement(tag);
  node.textContent = label;
  return node;
}

function describe(event) {
  if (event.kind === 'click') {
    const t = event.target;
    if (!t) return ['Click', 'No unique target', 'Cannot replay this click'];
    const name = t.by === 'id' ? '#' + t.value : t.by + '=' + t.value;
    return ['Click', name, t.tag];
  }
  if (event.kind === 'navigate') return ['Navigate', event.page, event.via];
  const status = event.status ? 'HTTP ' + event.status : 'Network error';
  const evidence = event.link ? (event.link.evidence === 'dispatch' ? 'During click ' : 'Near click ') + event.link.click : 'Unlinked';
  return [status, event.path || 'Path omitted', event.source.toUpperCase() + ' · ' + evidence];
}

function eventRow(entry, i) {
  const [title, detail, meta] = describe(entry.event);
  const row = document.createElement('li');
  row.className = entry.event.kind;
  const index = textNode('span', String(i + 1).padStart(2, '0'));
  index.className = 'index';
  const label = textNode('strong', title);
  const clock = textNode('time', (entry.at_ms / 1000).toFixed(2) + 's');
  const info = textNode('div', detail);
  info.title = detail;
  row.append(index, label, clock, info, textNode('small', meta));
  return row;
}

function appendEvent(entry) {
  const timeline = $('timeline');
  const follow = $('events').scrollHeight - $('events').scrollTop - $('events').clientHeight < 40;
  timeline.append(eventRow(entry, entries.length));
  entries.push(entry);
  $('no-events').hidden = true;
  $('count').textContent = String(entries.length);
  if (follow) $('events').scrollTop = $('events').scrollHeight;
}

const engineNames = {webkit: 'WebKit', webview2: 'WebView2'};
function preview({purpose, session, engine, destination, current}) {
  const save = purpose === 'save';
  const replay = purpose === 'replay';
  $('version').textContent = '.relay / v' + session.version;
  $('source').textContent = session.origin + session.initial_page;
  const count = session.events.length;
  const summary = [formatSize(session.viewport), engineNames[session.engine], count + (count === 1 ? ' event' : ' events')];
  if (session.engine !== engine) summary.push('Local engine is ' + engineNames[engine]);
  $('summary').textContent = summary.join(' · ');
  $('review-events').replaceChildren(...session.events.map(eventRow));
  $('review-note').textContent = replay
    ? 'Clicks can change local data. Only approve an authorized test app. Each step runs on your command.'
    : save ? 'Check paths and target names for private data. Queries, fragments and form values are omitted.'
    : 'Import only loads these events. Replay requires separate approval.';
  $('accept').textContent = replay ? 'Start replay' : save ? 'Save file' : 'Import session';
  $('destination-row').hidden = !replay;
  $('destination').value = destination || '';
  $('use-current').hidden = !current;
  $('use-current').title = current || '';
  $('use-current').onclick = () => {
    $('destination').value = current;
    $('review-error').hidden = true;
  };
  $('review-error').hidden = true;
  $('preview').showModal();
  if (replay) {
    $('destination').focus();
    $('destination').select();
  }
  $('review-events').scrollTop = 0;
}

$('cancel').onclick = () => post('cancel');
$('preview').oncancel = event => { event.preventDefault(); post('cancel'); };
$('accept').onclick = () => post('accept', {destination: $('destination').value.trim()});
$('destination').oninput = () => { $('review-error').hidden = true; };

$('record').onclick = () => execute(recording || progress ? ':stop' : ':record');
$('event-toggle').onclick = () => panel(pane === 'events' ? '' : 'events');

function measure() {
  const rect = $('workspace').getBoundingClientRect();
  area = {
    x: Math.round(rect.left) + 7, y: Math.round(rect.top) + 7,
    width: Math.max(1, Math.round(rect.width) - 14), height: Math.max(1, Math.round(rect.height) - 14)
  };
  post('layout', area);
  dimensions();
}
const layout = new ResizeObserver(measure);

window.relay = data => {
  if (data.reset) {
    entries = data.entries || [];
    $('timeline').replaceChildren(...entries.map(eventRow));
    $('count').textContent = String(entries.length);
    $('no-events').hidden = !!entries.length;
    $('events').scrollTop = 0;
  }
  if (data.preview) preview(data.preview);
  if (data.reviewError || data.reviewOrigin) {
    $('review-error').hidden = false;
    $('review-error').textContent = data.reviewError || 'Confirm this destination to continue.';
    if (data.reviewOrigin) $('destination').value = data.reviewOrigin;
    else $('destination').focus();
  }
  if (data.closePreview) {
    $('preview').close();
    $('review-events').replaceChildren();
  }
  if ('recording' in data) {
    recording = data.recording;
    sessionTools();
  }
  if ('progress' in data) playback(data.progress);
  if (data.append) appendEvent(data.append);
  if (data.panel !== undefined) panel(data.panel);
  if (data.toggle) panel(pane === data.toggle ? '' : data.toggle);
  if (data.presets) presets(data.presets);
  if (data.frame) resize(data);
  if (data.commands) commands = data.commands;
  if (data.focus) focus(data.focus);
  if (data.status !== undefined) {
    $('status').textContent = $('status').title = data.status;
    $('status').classList.toggle('error', !!data.error);
  }
  if ('url' in data) {
    currentUrl = data.url || '';
    if (document.activeElement !== address) address.value = currentUrl;
    $('empty').hidden = !!currentUrl;
    $('back').disabled = !data.canBack;
    $('forward').disabled = !data.canForward;
    $('refresh').disabled = !currentUrl;
    sessionTools();
    measured = data.size;
    dimensions();
  }
};
for (const key of document.querySelectorAll('kbd[data-key]')) key.textContent = (mac ? 'Cmd ' : 'Ctrl ') + key.dataset.key;
grain();
layout.observe($('workspace'));
post('ready');
