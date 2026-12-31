(() => {
  if (window !== top || !['http:', 'https:'].includes(location.protocol)) return;
  const send = window.ipc.postMessage.bind(window.ipc);
  const stringify = JSON.stringify;
  const post = data => send(stringify(data));
  const size = () => post({kind: 'size', width: innerWidth, height: innerHeight});
  const locationChanged = () => post({kind: 'location'});
  let watch = null;
  let serial = 0;
  let click = null;
  let replaying = null;

  function observe(mode, epoch) {
    watch = mode ? {mode, epoch} : null;
    click = null;
    serial = 0;
    if (mode === 'replay') requestAnimationFrame(size);
    return {width: innerWidth, height: innerHeight};
  }

  function sensitive(node) {
    if (node.closest('textarea, [contenteditable], [data-relay-ignore]')) return true;
    return node.localName === 'input' && !['submit', 'button', 'checkbox', 'radio'].includes(node.type);
  }

  const attributes = ['data-relay', 'data-testid', 'data-test', 'id'];
  function identify(node) {
    if (node.getRootNode() !== document) return null;
    const control = node.closest('button, a, input, summary, [role=button], [role=tab], [role=menuitem], [data-relay], [data-test], [data-testid]') || node;
    for (const by of attributes) {
      const value = control.getAttribute(by);
      if (!value || !/^[a-zA-Z][a-zA-Z0-9_-]{0,47}$/.test(value)) continue;
      if (document.querySelectorAll('[' + by + '="' + value + '"]').length === 1) {
        return {tag: control.localName, by, value};
      }
    }
    return null;
  }

  addEventListener('click', event => {
    if (!watch || event.button !== 0) return;
    const node = event.composedPath()[0];
    if (watch.mode === 'record') {
      if (!event.isTrusted) return;
      click = null;
      if (!(node instanceof Element) || sensitive(node)) return;
      if (node.closest('label')?.control && !node.matches('input, button, select')) return;
      click = {serial: ++serial, time: performance.now(), event};
      post({kind: 'click', epoch: watch.epoch, serial, target: identify(node)});
    } else if (replaying && node === replaying.node && !replaying.fired) {
      replaying.fired = true;
      click = {serial: replaying.number, time: performance.now(), event};
    } else {
      if (event.isTrusted) click = null;
      return;
    }
    // Release the DOM reference after dispatch, retaining only the short correlation window.
    const captured = click;
    setTimeout(() => { captured.event = null; }, 0);
  }, true);

  const activate = HTMLElement.prototype.click;
  function run({epoch, origin, page, viewport, target, number}) {
    if (watch?.mode !== 'replay' || watch.epoch !== epoch) return 'inactive';
    if (location.origin !== origin || location.pathname !== page) return 'page';
    if (innerWidth !== viewport.width || innerHeight !== viewport.height) return 'size';
    if (!attributes.includes(target.by) || !/^[a-zA-Z][a-zA-Z0-9_-]{0,47}$/.test(target.value)) return 'invalid';
    const selector = '[' + target.by + '="' + target.value + '"]';
    const matches = document.querySelectorAll(selector);
    if (!matches.length) return 'missing';
    if (matches.length !== 1) return 'multiple';
    const node = matches[0];
    if (!(node instanceof HTMLElement) || node.localName !== target.tag) return 'changed';
    if (sensitive(node) || node.closest('label')?.control && !node.matches('input, button, select')) return 'private';
    if (node.matches(':disabled') || node.closest('[inert], [aria-disabled="true"]')) return 'disabled';
    node.scrollIntoView({behavior: 'instant', block: 'nearest', inline: 'nearest'});
    const box = node.getBoundingClientRect();
    const style = getComputedStyle(node);
    if (!box.width || !box.height || style.visibility !== 'visible' || Number(style.opacity) === 0) return 'hidden';
    const x = (Math.max(0, box.left) + Math.min(innerWidth, box.right)) / 2;
    const y = (Math.max(0, box.top) + Math.min(innerHeight, box.bottom)) / 2;
    if (!node.contains(document.elementFromPoint(x, y))) return 'obscured';
    if (!node.isConnected || node.getAttribute(target.by) !== target.value) return 'changed';
    replaying = {node, number, fired: false};
    try {
      Reflect.apply(activate, node, []);
      return replaying.fired ? 'ok' : 'inactive';
    } finally { replaying = null; }
  }

  function requestContext() {
    if (click && performance.now() - click.time < 1500) {
      return {serial: click.serial, evidence: click.event?.eventPhase ? 'dispatch' : 'recent'};
    }
    return {serial: null, evidence: null};
  }

  function pathOf(value) {
    if (!value) return null;
    try {
      const url = new URL(value, document.baseURI);
      return url.origin === location.origin && url.pathname.length <= 512 ? url.pathname : null;
    } catch { return null; }
  }

  function report(active, source, status, path, context) {
    if (active === watch && (status === 0 || status >= 400 && status <= 599)) {
      post({kind: 'failure', epoch: active.epoch, failure: {source, status, path, ...context}});
    }
  }

  const originalFetch = window.fetch;
  window.fetch = function(...args) {
    const result = Reflect.apply(originalFetch, this, args);
    if (!watch) return result;
    const active = watch;
    const context = requestContext();
    const input = args[0];
    const path = pathOf(typeof input === 'string' ? input : input instanceof Request ? input.url : null);
    return result.then(response => {
      if (response.status >= 400) report(active, 'fetch', response.status, pathOf(response.url), context);
      return response;
    }, error => {
      if (error?.name !== 'AbortError') report(active, 'fetch', 0, path, context);
      throw error;
    });
  };

  const originalSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function(...args) {
    if (!watch) return Reflect.apply(originalSend, this, args);
    const active = watch;
    const context = requestContext();
    const complete = () => {
      cleanup();
      if (this.status >= 400) report(active, 'xhr', this.status, pathOf(this.responseURL), context);
    };
    const failed = () => {
      cleanup();
      report(active, 'xhr', 0, null, context);
    };
    const cleanup = () => {
      this.removeEventListener('load', complete);
      this.removeEventListener('error', failed);
      this.removeEventListener('timeout', failed);
      this.removeEventListener('abort', cleanup);
    };
    this.addEventListener('load', complete);
    this.addEventListener('error', failed);
    this.addEventListener('timeout', failed);
    this.addEventListener('abort', cleanup);
    try { return Reflect.apply(originalSend, this, args); }
    catch (error) { cleanup(); throw error; }
  };

  addEventListener('resize', size);
  addEventListener('pageshow', () => { size(); locationChanged(); });
  addEventListener('pagehide', () => observe(null, 0));
  addEventListener('popstate', locationChanged);
  addEventListener('hashchange', locationChanged);
  for (const key of ['pushState', 'replaceState']) {
    const original = history[key];
    history[key] = function(...args) {
      const result = Reflect.apply(original, this, args);
      locationChanged();
      return result;
    };
  }
  addEventListener('keydown', event => {
    if (!event.isTrusted || !event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
    const key = event.key.toLowerCase();
    if (key === 'l' || key === 'k') {
      event.preventDefault();
      post({kind: key === 'k' ? 'commands' : 'address'});
    }
  }, true);

  Object.defineProperty(window, '__relay', {value: Object.freeze({observe, run})});
})();
