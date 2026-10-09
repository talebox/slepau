// modules are defined as an array
// [ module function, map of requires ]
//
// map of requires is short require name -> numeric require
//
// anything defined in a previous bundle is accessed via the
// orig method which is the require for previous bundles

(function (
  modules,
  entry,
  mainEntry,
  parcelRequireName,
  externals,
  distDir,
  publicUrl,
  devServer
) {
  /* eslint-disable no-undef */
  var globalObject =
    typeof globalThis !== 'undefined'
      ? globalThis
      : typeof self !== 'undefined'
      ? self
      : typeof window !== 'undefined'
      ? window
      : typeof global !== 'undefined'
      ? global
      : {};
  /* eslint-enable no-undef */

  // Save the require from previous bundle to this closure if any
  var previousRequire =
    typeof globalObject[parcelRequireName] === 'function' &&
    globalObject[parcelRequireName];

  var importMap = previousRequire.i || {};
  var cache = previousRequire.cache || {};
  // Do not use `require` to prevent Webpack from trying to bundle this call
  var nodeRequire =
    typeof module !== 'undefined' &&
    typeof module.require === 'function' &&
    module.require.bind(module);

  function newRequire(name, jumped) {
    if (!cache[name]) {
      if (!modules[name]) {
        if (externals[name]) {
          return externals[name];
        }
        // if we cannot find the module within our internal map or
        // cache jump to the current global require ie. the last bundle
        // that was added to the page.
        var currentRequire =
          typeof globalObject[parcelRequireName] === 'function' &&
          globalObject[parcelRequireName];
        if (!jumped && currentRequire) {
          return currentRequire(name, true);
        }

        // If there are other bundles on this page the require from the
        // previous one is saved to 'previousRequire'. Repeat this as
        // many times as there are bundles until the module is found or
        // we exhaust the require chain.
        if (previousRequire) {
          return previousRequire(name, true);
        }

        // Try the node require function if it exists.
        if (nodeRequire && typeof name === 'string') {
          return nodeRequire(name);
        }

        var err = new Error("Cannot find module '" + name + "'");
        err.code = 'MODULE_NOT_FOUND';
        throw err;
      }

      localRequire.resolve = resolve;
      localRequire.cache = {};

      var module = (cache[name] = new newRequire.Module(name));

      modules[name][0].call(
        module.exports,
        localRequire,
        module,
        module.exports,
        globalObject
      );
    }

    return cache[name].exports;

    function localRequire(x) {
      var res = localRequire.resolve(x);
      if (res === false) {
        return {};
      }
      // Synthesize a module to follow re-exports.
      if (Array.isArray(res)) {
        var m = {__esModule: true};
        res.forEach(function (v) {
          var key = v[0];
          var id = v[1];
          var exp = v[2] || v[0];
          var x = newRequire(id);
          if (key === '*') {
            Object.keys(x).forEach(function (key) {
              if (
                key === 'default' ||
                key === '__esModule' ||
                Object.prototype.hasOwnProperty.call(m, key)
              ) {
                return;
              }

              Object.defineProperty(m, key, {
                enumerable: true,
                get: function () {
                  return x[key];
                },
              });
            });
          } else if (exp === '*') {
            Object.defineProperty(m, key, {
              enumerable: true,
              value: x,
            });
          } else {
            Object.defineProperty(m, key, {
              enumerable: true,
              get: function () {
                if (exp === 'default') {
                  return x.__esModule ? x.default : x;
                }
                return x[exp];
              },
            });
          }
        });
        return m;
      }
      return newRequire(res);
    }

    function resolve(x) {
      var id = modules[name][1][x];
      return id != null ? id : x;
    }
  }

  function Module(moduleName) {
    this.id = moduleName;
    this.bundle = newRequire;
    this.require = nodeRequire;
    this.exports = {};
  }

  newRequire.isParcelRequire = true;
  newRequire.Module = Module;
  newRequire.modules = modules;
  newRequire.cache = cache;
  newRequire.parent = previousRequire;
  newRequire.distDir = distDir;
  newRequire.publicUrl = publicUrl;
  newRequire.devServer = devServer;
  newRequire.i = importMap;
  newRequire.register = function (id, exports) {
    modules[id] = [
      function (require, module) {
        module.exports = exports;
      },
      {},
    ];
  };

  // Only insert newRequire.load when it is actually used.
  // The code in this file is linted against ES5, so dynamic import is not allowed.
  // INSERT_LOAD_HERE

  Object.defineProperty(newRequire, 'root', {
    get: function () {
      return globalObject[parcelRequireName];
    },
  });

  globalObject[parcelRequireName] = newRequire;

  for (var i = 0; i < entry.length; i++) {
    newRequire(entry[i]);
  }

  if (mainEntry) {
    // Expose entry point to Node, AMD or browser globals
    // Based on https://github.com/ForbesLindesay/umd/blob/master/template.js
    var mainExports = newRequire(mainEntry);

    // CommonJS
    if (typeof exports === 'object' && typeof module !== 'undefined') {
      module.exports = mainExports;

      // RequireJS
    } else if (typeof define === 'function' && define.amd) {
      define(function () {
        return mainExports;
      });
    }
  }
})({"90ej3":[function(require,module,exports,__globalThis) {
var global = arguments[3];
var HMR_HOST = null;
var HMR_PORT = 1234;
var HMR_SERVER_PORT = 1234;
var HMR_SECURE = false;
var HMR_ENV_HASH = "9df9613331df6fc8";
var HMR_USE_SSE = false;
module.bundle.HMR_BUNDLE_ID = "a92b5215af13bb2d";
"use strict";
/* global HMR_HOST, HMR_PORT, HMR_SERVER_PORT, HMR_ENV_HASH, HMR_SECURE, HMR_USE_SSE, chrome, browser, __parcel__import__, __parcel__importScripts__, ServiceWorkerGlobalScope */ /*::
import type {
  HMRAsset,
  HMRMessage,
} from '@parcel/reporter-dev-server/src/HMRServer.js';
interface ParcelRequire {
  (string): mixed;
  cache: {|[string]: ParcelModule|};
  hotData: {|[string]: mixed|};
  Module: any;
  parent: ?ParcelRequire;
  isParcelRequire: true;
  modules: {|[string]: [Function, {|[string]: string|}]|};
  HMR_BUNDLE_ID: string;
  root: ParcelRequire;
}
interface ParcelModule {
  hot: {|
    data: mixed,
    accept(cb: (Function) => void): void,
    dispose(cb: (mixed) => void): void,
    // accept(deps: Array<string> | string, cb: (Function) => void): void,
    // decline(): void,
    _acceptCallbacks: Array<(Function) => void>,
    _disposeCallbacks: Array<(mixed) => void>,
  |};
}
interface ExtensionContext {
  runtime: {|
    reload(): void,
    getURL(url: string): string;
    getManifest(): {manifest_version: number, ...};
  |};
}
declare var module: {bundle: ParcelRequire, ...};
declare var HMR_HOST: string;
declare var HMR_PORT: string;
declare var HMR_SERVER_PORT: string;
declare var HMR_ENV_HASH: string;
declare var HMR_SECURE: boolean;
declare var HMR_USE_SSE: boolean;
declare var chrome: ExtensionContext;
declare var browser: ExtensionContext;
declare var __parcel__import__: (string) => Promise<void>;
declare var __parcel__importScripts__: (string) => Promise<void>;
declare var globalThis: typeof self;
declare var ServiceWorkerGlobalScope: Object;
*/ var OVERLAY_ID = '__parcel__error__overlay__';
var OldModule = module.bundle.Module;
function Module(moduleName) {
    OldModule.call(this, moduleName);
    this.hot = {
        data: module.bundle.hotData[moduleName],
        _acceptCallbacks: [],
        _disposeCallbacks: [],
        accept: function(fn) {
            this._acceptCallbacks.push(fn || function() {});
        },
        dispose: function(fn) {
            this._disposeCallbacks.push(fn);
        }
    };
    module.bundle.hotData[moduleName] = undefined;
}
module.bundle.Module = Module;
module.bundle.hotData = {};
var checkedAssets /*: {|[string]: boolean|} */ , disposedAssets /*: {|[string]: boolean|} */ , assetsToDispose /*: Array<[ParcelRequire, string]> */ , assetsToAccept /*: Array<[ParcelRequire, string]> */ , bundleNotFound = false;
function getHostname() {
    return HMR_HOST || (typeof location !== 'undefined' && location.protocol.indexOf('http') === 0 ? location.hostname : 'localhost');
}
function getPort() {
    return HMR_PORT || (typeof location !== 'undefined' ? location.port : HMR_SERVER_PORT);
}
// eslint-disable-next-line no-redeclare
let WebSocket = globalThis.WebSocket;
if (!WebSocket && typeof module.bundle.root === 'function') try {
    // eslint-disable-next-line no-global-assign
    WebSocket = module.bundle.root('ws');
} catch  {
// ignore.
}
var hostname = getHostname();
var port = getPort();
var protocol = HMR_SECURE || typeof location !== 'undefined' && location.protocol === 'https:' && ![
    'localhost',
    '127.0.0.1',
    '0.0.0.0'
].includes(hostname) ? 'wss' : 'ws';
// eslint-disable-next-line no-redeclare
var parent = module.bundle.parent;
if (!parent || !parent.isParcelRequire) {
    // Web extension context
    var extCtx = typeof browser === 'undefined' ? typeof chrome === 'undefined' ? null : chrome : browser;
    // Safari doesn't support sourceURL in error stacks.
    // eval may also be disabled via CSP, so do a quick check.
    var supportsSourceURL = false;
    try {
        (0, eval)('throw new Error("test"); //# sourceURL=test.js');
    } catch (err) {
        supportsSourceURL = err.stack.includes('test.js');
    }
    var ws;
    if (HMR_USE_SSE) ws = new EventSource('/__parcel_hmr');
    else try {
        // If we're running in the dev server's node runner, listen for messages on the parent port.
        let { workerData, parentPort } = module.bundle.root('node:worker_threads') /*: any*/ ;
        if (workerData !== null && workerData !== void 0 && workerData.__parcel) {
            parentPort.on('message', async (message)=>{
                try {
                    await handleMessage(message);
                    parentPort.postMessage('updated');
                } catch  {
                    parentPort.postMessage('restart');
                }
            });
            // After the bundle has finished running, notify the dev server that the HMR update is complete.
            queueMicrotask(()=>parentPort.postMessage('ready'));
        }
    } catch  {
        if (typeof WebSocket !== 'undefined') try {
            ws = new WebSocket(protocol + '://' + hostname + (port ? ':' + port : '') + '/');
        } catch (err) {
            // Ignore cloudflare workers error.
            if (err.message && !err.message.includes('Disallowed operation called within global scope')) console.error(err.message);
        }
    }
    if (ws) {
        // $FlowFixMe
        ws.onmessage = async function(event /*: {data: string, ...} */ ) {
            var data /*: HMRMessage */  = JSON.parse(event.data);
            await handleMessage(data);
        };
        if (ws instanceof WebSocket) {
            ws.onerror = function(e) {
                if (e.message) console.error(e.message);
            };
            ws.onclose = function() {
                console.warn("[parcel] \uD83D\uDEA8 Connection to the HMR server was lost");
            };
        }
    }
}
async function handleMessage(data /*: HMRMessage */ ) {
    checkedAssets = {} /*: {|[string]: boolean|} */ ;
    disposedAssets = {} /*: {|[string]: boolean|} */ ;
    assetsToAccept = [];
    assetsToDispose = [];
    bundleNotFound = false;
    if (data.type === 'reload') fullReload();
    else if (data.type === 'update') {
        // Remove error overlay if there is one
        if (typeof document !== 'undefined') removeErrorOverlay();
        let assets = data.assets;
        // Handle HMR Update
        let handled = assets.every((asset)=>{
            return asset.type === 'css' || asset.type === 'js' && hmrAcceptCheck(module.bundle.root, asset.id, asset.depsByBundle);
        });
        // Dispatch a custom event in case a bundle was not found. This might mean
        // an asset on the server changed and we should reload the page. This event
        // gives the client an opportunity to refresh without losing state
        // (e.g. via React Server Components). If e.preventDefault() is not called,
        // we will trigger a full page reload.
        if (handled && bundleNotFound && assets.some((a)=>a.envHash !== HMR_ENV_HASH) && typeof window !== 'undefined' && typeof CustomEvent !== 'undefined') handled = !window.dispatchEvent(new CustomEvent('parcelhmrreload', {
            cancelable: true
        }));
        if (handled) {
            console.clear();
            // Dispatch custom event so other runtimes (e.g React Refresh) are aware.
            if (typeof window !== 'undefined' && typeof CustomEvent !== 'undefined') window.dispatchEvent(new CustomEvent('parcelhmraccept'));
            await hmrApplyUpdates(assets);
            hmrDisposeQueue();
            // Run accept callbacks. This will also re-execute other disposed assets in topological order.
            let processedAssets = {};
            for(let i = 0; i < assetsToAccept.length; i++){
                let id = assetsToAccept[i][1];
                if (!processedAssets[id]) {
                    hmrAccept(assetsToAccept[i][0], id);
                    processedAssets[id] = true;
                }
            }
        } else fullReload();
    }
    if (data.type === 'error') {
        // Log parcel errors to console
        for (let ansiDiagnostic of data.diagnostics.ansi){
            let stack = ansiDiagnostic.codeframe ? ansiDiagnostic.codeframe : ansiDiagnostic.stack;
            console.error("\uD83D\uDEA8 [parcel]: " + ansiDiagnostic.message + '\n' + stack + '\n\n' + ansiDiagnostic.hints.join('\n'));
        }
        if (typeof document !== 'undefined') {
            // Render the fancy html overlay
            removeErrorOverlay();
            var overlay = createErrorOverlay(data.diagnostics.html);
            // $FlowFixMe
            document.body.appendChild(overlay);
        }
    }
}
function removeErrorOverlay() {
    var overlay = document.getElementById(OVERLAY_ID);
    if (overlay) {
        overlay.remove();
        console.log("[parcel] \u2728 Error resolved");
    }
}
function createErrorOverlay(diagnostics) {
    var overlay = document.createElement('div');
    overlay.id = OVERLAY_ID;
    let errorHTML = '<div style="background: black; opacity: 0.85; font-size: 16px; color: white; position: fixed; height: 100%; width: 100%; top: 0px; left: 0px; padding: 30px; font-family: Menlo, Consolas, monospace; z-index: 9999;">';
    for (let diagnostic of diagnostics){
        let stack = diagnostic.frames.length ? diagnostic.frames.reduce((p, frame)=>{
            return `${p}
<a href="${protocol === 'wss' ? 'https' : 'http'}://${hostname}:${port}/__parcel_launch_editor?file=${encodeURIComponent(frame.location)}" style="text-decoration: underline; color: #888" onclick="fetch(this.href); return false">${frame.location}</a>
${frame.code}`;
        }, '') : diagnostic.stack;
        errorHTML += `
      <div>
        <div style="font-size: 18px; font-weight: bold; margin-top: 20px;">
          \u{1F6A8} ${diagnostic.message}
        </div>
        <pre>${stack}</pre>
        <div>
          ${diagnostic.hints.map((hint)=>"<div>\uD83D\uDCA1 " + hint + '</div>').join('')}
        </div>
        ${diagnostic.documentation ? `<div>\u{1F4DD} <a style="color: violet" href="${diagnostic.documentation}" target="_blank">Learn more</a></div>` : ''}
      </div>
    `;
    }
    errorHTML += '</div>';
    overlay.innerHTML = errorHTML;
    return overlay;
}
function fullReload() {
    if (typeof location !== 'undefined' && 'reload' in location) location.reload();
    else if (typeof extCtx !== 'undefined' && extCtx && extCtx.runtime && extCtx.runtime.reload) extCtx.runtime.reload();
    else try {
        let { workerData, parentPort } = module.bundle.root('node:worker_threads') /*: any*/ ;
        if (workerData !== null && workerData !== void 0 && workerData.__parcel) parentPort.postMessage('restart');
    } catch (err) {
        console.error("[parcel] \u26A0\uFE0F An HMR update was not accepted. Please restart the process.");
    }
}
function getParents(bundle, id) /*: Array<[ParcelRequire, string]> */ {
    var modules = bundle.modules;
    if (!modules) return [];
    var parents = [];
    var k, d, dep;
    for(k in modules)for(d in modules[k][1]){
        dep = modules[k][1][d];
        if (dep === id || Array.isArray(dep) && dep[dep.length - 1] === id) parents.push([
            bundle,
            k
        ]);
    }
    if (bundle.parent) parents = parents.concat(getParents(bundle.parent, id));
    return parents;
}
function updateLink(link) {
    var href = link.getAttribute('href');
    if (!href) return;
    var newLink = link.cloneNode();
    newLink.onload = function() {
        if (link.parentNode !== null) // $FlowFixMe
        link.parentNode.removeChild(link);
    };
    newLink.setAttribute('href', // $FlowFixMe
    href.split('?')[0] + '?' + Date.now());
    // $FlowFixMe
    link.parentNode.insertBefore(newLink, link.nextSibling);
}
var cssTimeout = null;
function reloadCSS() {
    if (cssTimeout || typeof document === 'undefined') return;
    cssTimeout = setTimeout(function() {
        var links = document.querySelectorAll('link[rel="stylesheet"]');
        for(var i = 0; i < links.length; i++){
            // $FlowFixMe[incompatible-type]
            var href /*: string */  = links[i].getAttribute('href');
            var hostname = getHostname();
            var servedFromHMRServer = hostname === 'localhost' ? new RegExp('^(https?:\\/\\/(0.0.0.0|127.0.0.1)|localhost):' + getPort()).test(href) : href.indexOf(hostname + ':' + getPort());
            var absolute = /^https?:\/\//i.test(href) && href.indexOf(location.origin) !== 0 && !servedFromHMRServer;
            if (!absolute) updateLink(links[i]);
        }
        cssTimeout = null;
    }, 50);
}
function hmrDownload(asset) {
    if (asset.type === 'js') {
        if (typeof document !== 'undefined') {
            let script = document.createElement('script');
            script.src = asset.url + '?t=' + Date.now();
            if (asset.outputFormat === 'esmodule') script.type = 'module';
            return new Promise((resolve, reject)=>{
                var _document$head;
                script.onload = ()=>resolve(script);
                script.onerror = reject;
                (_document$head = document.head) === null || _document$head === void 0 || _document$head.appendChild(script);
            });
        } else if (typeof importScripts === 'function') {
            // Worker scripts
            if (asset.outputFormat === 'esmodule') return import(asset.url + '?t=' + Date.now());
            else return new Promise((resolve, reject)=>{
                try {
                    importScripts(asset.url + '?t=' + Date.now());
                    resolve();
                } catch (err) {
                    reject(err);
                }
            });
        }
    }
}
async function hmrApplyUpdates(assets) {
    global.parcelHotUpdate = Object.create(null);
    let scriptsToRemove;
    try {
        // If sourceURL comments aren't supported in eval, we need to load
        // the update from the dev server over HTTP so that stack traces
        // are correct in errors/logs. This is much slower than eval, so
        // we only do it if needed (currently just Safari).
        // https://bugs.webkit.org/show_bug.cgi?id=137297
        // This path is also taken if a CSP disallows eval.
        if (!supportsSourceURL) {
            let promises = assets.map((asset)=>{
                var _hmrDownload;
                return (_hmrDownload = hmrDownload(asset)) === null || _hmrDownload === void 0 ? void 0 : _hmrDownload.catch((err)=>{
                    // Web extension fix
                    if (extCtx && extCtx.runtime && extCtx.runtime.getManifest().manifest_version == 3 && typeof ServiceWorkerGlobalScope != 'undefined' && global instanceof ServiceWorkerGlobalScope) {
                        extCtx.runtime.reload();
                        return;
                    }
                    throw err;
                });
            });
            scriptsToRemove = await Promise.all(promises);
        }
        assets.forEach(function(asset) {
            hmrApply(module.bundle.root, asset);
        });
    } finally{
        delete global.parcelHotUpdate;
        if (scriptsToRemove) scriptsToRemove.forEach((script)=>{
            if (script) {
                var _document$head2;
                (_document$head2 = document.head) === null || _document$head2 === void 0 || _document$head2.removeChild(script);
            }
        });
    }
}
function hmrApply(bundle /*: ParcelRequire */ , asset /*:  HMRAsset */ ) {
    var modules = bundle.modules;
    if (!modules) return;
    if (asset.type === 'css') reloadCSS();
    else if (asset.type === 'js') {
        let deps = asset.depsByBundle[bundle.HMR_BUNDLE_ID];
        if (deps) {
            if (modules[asset.id]) {
                // Remove dependencies that are removed and will become orphaned.
                // This is necessary so that if the asset is added back again, the cache is gone, and we prevent a full page reload.
                let oldDeps = modules[asset.id][1];
                for(let dep in oldDeps)if (!deps[dep] || deps[dep] !== oldDeps[dep]) {
                    let id = oldDeps[dep];
                    let parents = getParents(module.bundle.root, id);
                    if (parents.length === 1) hmrDelete(module.bundle.root, id);
                }
            }
            if (supportsSourceURL) // Global eval. We would use `new Function` here but browser
            // support for source maps is better with eval.
            (0, eval)(asset.output);
            // $FlowFixMe
            let fn = global.parcelHotUpdate[asset.id];
            modules[asset.id] = [
                fn,
                deps
            ];
        }
        // Always traverse to the parent bundle, even if we already replaced the asset in this bundle.
        // This is required in case modules are duplicated. We need to ensure all instances have the updated code.
        if (bundle.parent) hmrApply(bundle.parent, asset);
    }
}
function hmrDelete(bundle, id) {
    let modules = bundle.modules;
    if (!modules) return;
    if (modules[id]) {
        // Collect dependencies that will become orphaned when this module is deleted.
        let deps = modules[id][1];
        let orphans = [];
        for(let dep in deps){
            let parents = getParents(module.bundle.root, deps[dep]);
            if (parents.length === 1) orphans.push(deps[dep]);
        }
        // Delete the module. This must be done before deleting dependencies in case of circular dependencies.
        delete modules[id];
        delete bundle.cache[id];
        // Now delete the orphans.
        orphans.forEach((id)=>{
            hmrDelete(module.bundle.root, id);
        });
    } else if (bundle.parent) hmrDelete(bundle.parent, id);
}
function hmrAcceptCheck(bundle /*: ParcelRequire */ , id /*: string */ , depsByBundle /*: ?{ [string]: { [string]: string } }*/ ) {
    checkedAssets = {};
    if (hmrAcceptCheckOne(bundle, id, depsByBundle)) return true;
    // Traverse parents breadth first. All possible ancestries must accept the HMR update, or we'll reload.
    let parents = getParents(module.bundle.root, id);
    let accepted = false;
    while(parents.length > 0){
        let v = parents.shift();
        let a = hmrAcceptCheckOne(v[0], v[1], null);
        if (a) // If this parent accepts, stop traversing upward, but still consider siblings.
        accepted = true;
        else if (a !== null) {
            // Otherwise, queue the parents in the next level upward.
            let p = getParents(module.bundle.root, v[1]);
            if (p.length === 0) {
                // If there are no parents, then we've reached an entry without accepting. Reload.
                accepted = false;
                break;
            }
            parents.push(...p);
        }
    }
    return accepted;
}
function hmrAcceptCheckOne(bundle /*: ParcelRequire */ , id /*: string */ , depsByBundle /*: ?{ [string]: { [string]: string } }*/ ) {
    var modules = bundle.modules;
    if (!modules) return;
    if (depsByBundle && !depsByBundle[bundle.HMR_BUNDLE_ID]) {
        // If we reached the root bundle without finding where the asset should go,
        // there's nothing to do. Mark as "accepted" so we don't reload the page.
        if (!bundle.parent) {
            bundleNotFound = true;
            return true;
        }
        return hmrAcceptCheckOne(bundle.parent, id, depsByBundle);
    }
    if (checkedAssets[id]) return null;
    checkedAssets[id] = true;
    var cached = bundle.cache[id];
    if (!cached) return true;
    assetsToDispose.push([
        bundle,
        id
    ]);
    if (cached && cached.hot && cached.hot._acceptCallbacks.length) {
        assetsToAccept.push([
            bundle,
            id
        ]);
        return true;
    }
    return false;
}
function hmrDisposeQueue() {
    // Dispose all old assets.
    for(let i = 0; i < assetsToDispose.length; i++){
        let id = assetsToDispose[i][1];
        if (!disposedAssets[id]) {
            hmrDispose(assetsToDispose[i][0], id);
            disposedAssets[id] = true;
        }
    }
    assetsToDispose = [];
}
function hmrDispose(bundle /*: ParcelRequire */ , id /*: string */ ) {
    var cached = bundle.cache[id];
    bundle.hotData[id] = {};
    if (cached && cached.hot) cached.hot.data = bundle.hotData[id];
    if (cached && cached.hot && cached.hot._disposeCallbacks.length) cached.hot._disposeCallbacks.forEach(function(cb) {
        cb(bundle.hotData[id]);
    });
    delete bundle.cache[id];
}
function hmrAccept(bundle /*: ParcelRequire */ , id /*: string */ ) {
    // Execute the module.
    bundle(id);
    // Run the accept callbacks in the new version of the module.
    var cached = bundle.cache[id];
    if (cached && cached.hot && cached.hot._acceptCallbacks.length) {
        let assetsToAlsoAccept = [];
        cached.hot._acceptCallbacks.forEach(function(cb) {
            let additionalAssets = cb(function() {
                return getParents(module.bundle.root, id);
            });
            if (Array.isArray(additionalAssets) && additionalAssets.length) assetsToAlsoAccept.push(...additionalAssets);
        });
        if (assetsToAlsoAccept.length) {
            let handled = assetsToAlsoAccept.every(function(a) {
                return hmrAcceptCheck(a[0], a[1]);
            });
            if (!handled) return fullReload();
            hmrDisposeQueue();
        }
    }
}

},{}],"d2ME4":[function(require,module,exports,__globalThis) {
/**
 * Mounts the svelte app
 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
var _loginSvelte = require("./Login.svelte");
var _loginSvelteDefault = parcelHelpers.interopDefault(_loginSvelte);
const app = new (0, _loginSvelteDefault.default)({
    target: document.getElementById("app")
});

},{"./Login.svelte":"79kQG","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"79kQG":[function(require,module,exports,__globalThis) {
/* apps/login/Login.svelte generated by Svelte v3.59.2 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
var _internal = require("svelte/internal");
var _notificationsSvelte = require("@comps/Notifications.svelte");
var _notificationsSvelteDefault = parcelHelpers.interopDefault(_notificationsSvelte);
var _notifications = require("/common/stores/notifications");
var _network = require("@utils/network");
var _inviteSvelte = require("./Invite.svelte");
var _inviteSvelteDefault = parcelHelpers.interopDefault(_inviteSvelte);
var _viewJs = require("./view.js");
function add_css(target) {
    (0, _internal.append_styles)(target, "svelte-4mgfhc", ".container.svelte-4mgfhc input:invalid{background:#f008}.hint.svelte-4mgfhc.svelte-4mgfhc{font-size:0.85em;opacity:0.75;text-align:center}.container.svelte-4mgfhc .error-hint{color:#f00c;display:none}.container.svelte-4mgfhc input:invalid + .error-hint{display:initial}.container.svelte-4mgfhc input{width:100%;margin:0}.container.svelte-4mgfhc.svelte-4mgfhc{max-width:300px;padding:1em;margin:auto;gap:1em}.container.svelte-4mgfhc>.svelte-4mgfhc{margin:0}.container.svelte-4mgfhc>button.svelte-4mgfhc{margin-top:1em}h2.svelte-4mgfhc.svelte-4mgfhc{text-align:center}.pass.svelte-4mgfhc.svelte-4mgfhc{display:flex;align-items:center;gap:0.75em}.pass.svelte-4mgfhc input.svelte-4mgfhc{min-width:0;flex:1}.pass.svelte-4mgfhc a.svelte-4mgfhc{white-space:nowrap}");
}
// (92:1) {:else}
function create_else_block(ctx) {
    let input0;
    let t0;
    let div;
    let input1;
    let t1;
    let a;
    let t3;
    let button;
    let mounted;
    let dispose;
    return {
        c () {
            input0 = (0, _internal.element)("input");
            t0 = (0, _internal.space)();
            div = (0, _internal.element)("div");
            input1 = (0, _internal.element)("input");
            t1 = (0, _internal.space)();
            a = (0, _internal.element)("a");
            a.textContent = "Forgot?";
            t3 = (0, _internal.space)();
            button = (0, _internal.element)("button");
            button.textContent = "Login";
            (0, _internal.attr)(input0, "name", "user");
            (0, _internal.attr)(input0, "aria-label", "Username");
            (0, _internal.attr)(input0, "autocomplete", "username");
            (0, _internal.attr)(input0, "placeholder", "Username \uD83D\uDE42");
            (0, _internal.attr)(input0, "class", "svelte-4mgfhc");
            (0, _internal.attr)(input1, "type", "password");
            (0, _internal.attr)(input1, "name", "pass");
            (0, _internal.attr)(input1, "aria-label", "Password");
            (0, _internal.attr)(input1, "autocomplete", "current-password");
            (0, _internal.attr)(input1, "placeholder", "Password \uD83D\uDD11");
            (0, _internal.attr)(input1, "class", "svelte-4mgfhc");
            (0, _internal.attr)(a, "class", "hint svelte-4mgfhc");
            (0, _internal.attr)(a, "href", "/login/reset");
            (0, _internal.attr)(div, "class", "pass svelte-4mgfhc");
            (0, _internal.attr)(button, "type", "submit");
            (0, _internal.attr)(button, "class", "svelte-4mgfhc");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, input0, anchor);
            (0, _internal.insert)(target, t0, anchor);
            (0, _internal.insert)(target, div, anchor);
            (0, _internal.append)(div, input1);
            (0, _internal.append)(div, t1);
            (0, _internal.append)(div, a);
            (0, _internal.insert)(target, t3, anchor);
            (0, _internal.insert)(target, button, anchor);
            if (!mounted) {
                dispose = [
                    (0, _internal.listen)(a, "click", (0, _internal.prevent_default)(/*click_handler_1*/ ctx[8])),
                    (0, _internal.listen)(button, "click", (0, _internal.prevent_default)(/*onLogin*/ ctx[4]))
                ];
                mounted = true;
            }
        },
        p: (0, _internal.noop),
        i: (0, _internal.noop),
        o: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(input0);
            if (detaching) (0, _internal.detach)(t0);
            if (detaching) (0, _internal.detach)(div);
            if (detaching) (0, _internal.detach)(t3);
            if (detaching) (0, _internal.detach)(button);
            mounted = false;
            (0, _internal.run_all)(dispose);
        }
    };
}
// (58:29) 
function create_if_block_1(ctx) {
    let h2;
    let t1;
    let p0;
    let t3;
    let p1;
    let t5;
    let input0;
    let t6;
    let input1;
    let t7;
    let input2;
    let t8;
    let button;
    let t10;
    let a;
    let mounted;
    let dispose;
    return {
        c () {
            h2 = (0, _internal.element)("h2");
            h2.textContent = "Forgot your password?";
            t1 = (0, _internal.space)();
            p0 = (0, _internal.element)("p");
            p0.textContent = "Ask an admin for a reset link. It opens here \u2014 no old password needed.";
            t3 = (0, _internal.space)();
            p1 = (0, _internal.element)("p");
            p1.textContent = "Still know the old one? Change it here.";
            t5 = (0, _internal.space)();
            input0 = (0, _internal.element)("input");
            t6 = (0, _internal.space)();
            input1 = (0, _internal.element)("input");
            t7 = (0, _internal.space)();
            input2 = (0, _internal.element)("input");
            t8 = (0, _internal.space)();
            button = (0, _internal.element)("button");
            button.textContent = "Change password";
            t10 = (0, _internal.space)();
            a = (0, _internal.element)("a");
            a.textContent = "\u2190 Back";
            (0, _internal.attr)(h2, "class", "svelte-4mgfhc");
            (0, _internal.attr)(p0, "class", "svelte-4mgfhc");
            (0, _internal.attr)(p1, "class", "hint svelte-4mgfhc");
            (0, _internal.attr)(input0, "name", "user");
            (0, _internal.attr)(input0, "aria-label", "Username");
            (0, _internal.attr)(input0, "autocomplete", "username");
            (0, _internal.attr)(input0, "placeholder", "Username \uD83D\uDE42");
            (0, _internal.attr)(input0, "class", "svelte-4mgfhc");
            (0, _internal.attr)(input1, "type", "password");
            (0, _internal.attr)(input1, "name", "old_pass");
            (0, _internal.attr)(input1, "aria-label", "Old password");
            (0, _internal.attr)(input1, "autocomplete", "current-password");
            (0, _internal.attr)(input1, "placeholder", "Old password \uD83D\uDDDD\uFE0F");
            (0, _internal.attr)(input1, "class", "svelte-4mgfhc");
            (0, _internal.attr)(input2, "type", "password");
            (0, _internal.attr)(input2, "name", "pass");
            (0, _internal.attr)(input2, "aria-label", "New password");
            (0, _internal.attr)(input2, "autocomplete", "new-password");
            (0, _internal.attr)(input2, "placeholder", "New password \uD83D\uDD11");
            (0, _internal.attr)(input2, "class", "svelte-4mgfhc");
            (0, _internal.attr)(button, "type", "submit");
            (0, _internal.attr)(button, "class", "svelte-4mgfhc");
            (0, _internal.attr)(a, "class", "hint svelte-4mgfhc");
            (0, _internal.attr)(a, "href", "/login");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, h2, anchor);
            (0, _internal.insert)(target, t1, anchor);
            (0, _internal.insert)(target, p0, anchor);
            (0, _internal.insert)(target, t3, anchor);
            (0, _internal.insert)(target, p1, anchor);
            (0, _internal.insert)(target, t5, anchor);
            (0, _internal.insert)(target, input0, anchor);
            (0, _internal.insert)(target, t6, anchor);
            (0, _internal.insert)(target, input1, anchor);
            (0, _internal.insert)(target, t7, anchor);
            (0, _internal.insert)(target, input2, anchor);
            (0, _internal.insert)(target, t8, anchor);
            (0, _internal.insert)(target, button, anchor);
            (0, _internal.insert)(target, t10, anchor);
            (0, _internal.insert)(target, a, anchor);
            if (!mounted) {
                dispose = [
                    (0, _internal.listen)(button, "click", (0, _internal.prevent_default)(/*onChange*/ ctx[5])),
                    (0, _internal.listen)(a, "click", (0, _internal.prevent_default)(/*click_handler*/ ctx[7]))
                ];
                mounted = true;
            }
        },
        p: (0, _internal.noop),
        i: (0, _internal.noop),
        o: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(h2);
            if (detaching) (0, _internal.detach)(t1);
            if (detaching) (0, _internal.detach)(p0);
            if (detaching) (0, _internal.detach)(t3);
            if (detaching) (0, _internal.detach)(p1);
            if (detaching) (0, _internal.detach)(t5);
            if (detaching) (0, _internal.detach)(input0);
            if (detaching) (0, _internal.detach)(t6);
            if (detaching) (0, _internal.detach)(input1);
            if (detaching) (0, _internal.detach)(t7);
            if (detaching) (0, _internal.detach)(input2);
            if (detaching) (0, _internal.detach)(t8);
            if (detaching) (0, _internal.detach)(button);
            if (detaching) (0, _internal.detach)(t10);
            if (detaching) (0, _internal.detach)(a);
            mounted = false;
            (0, _internal.run_all)(dispose);
        }
    };
}
// (53:1) {#if view === "invite"}
function create_if_block(ctx) {
    let invite;
    let current;
    invite = new (0, _inviteSvelteDefault.default)({
        props: {
            path: /*path*/ ctx[2]
        }
    });
    return {
        c () {
            (0, _internal.create_component)(invite.$$.fragment);
        },
        m (target, anchor) {
            (0, _internal.mount_component)(invite, target, anchor);
            current = true;
        },
        p: (0, _internal.noop),
        i (local) {
            if (current) return;
            (0, _internal.transition_in)(invite.$$.fragment, local);
            current = true;
        },
        o (local) {
            (0, _internal.transition_out)(invite.$$.fragment, local);
            current = false;
        },
        d (detaching) {
            (0, _internal.destroy_component)(invite, detaching);
        }
    };
}
function create_fragment(ctx) {
    let notifications_1;
    let t;
    let form_1;
    let current_block_type_index;
    let if_block;
    let current;
    let mounted;
    let dispose;
    notifications_1 = new (0, _notificationsSvelteDefault.default)({});
    const if_block_creators = [
        create_if_block,
        create_if_block_1,
        create_else_block
    ];
    const if_blocks = [];
    function select_block_type(ctx, dirty) {
        if (/*view*/ ctx[0] === "invite") return 0;
        if (/*view*/ ctx[0] === "forgot") return 1;
        return 2;
    }
    current_block_type_index = select_block_type(ctx, -1);
    if_block = if_blocks[current_block_type_index] = if_block_creators[current_block_type_index](ctx);
    return {
        c () {
            (0, _internal.create_component)(notifications_1.$$.fragment);
            t = (0, _internal.space)();
            form_1 = (0, _internal.element)("form");
            if_block.c();
            (0, _internal.attr)(form_1, "class", "container fc svelte-4mgfhc");
        },
        m (target, anchor) {
            (0, _internal.mount_component)(notifications_1, target, anchor);
            (0, _internal.insert)(target, t, anchor);
            (0, _internal.insert)(target, form_1, anchor);
            if_blocks[current_block_type_index].m(form_1, null);
            /*form_1_binding*/ ctx[9](form_1);
            current = true;
            if (!mounted) {
                dispose = (0, _internal.listen)(window, "popstate", /*popstate_handler*/ ctx[6]);
                mounted = true;
            }
        },
        p (ctx, [dirty]) {
            let previous_block_index = current_block_type_index;
            current_block_type_index = select_block_type(ctx, dirty);
            if (current_block_type_index === previous_block_index) if_blocks[current_block_type_index].p(ctx, dirty);
            else {
                (0, _internal.group_outros)();
                (0, _internal.transition_out)(if_blocks[previous_block_index], 1, 1, ()=>{
                    if_blocks[previous_block_index] = null;
                });
                (0, _internal.check_outros)();
                if_block = if_blocks[current_block_type_index];
                if (!if_block) {
                    if_block = if_blocks[current_block_type_index] = if_block_creators[current_block_type_index](ctx);
                    if_block.c();
                } else if_block.p(ctx, dirty);
                (0, _internal.transition_in)(if_block, 1);
                if_block.m(form_1, null);
            }
        },
        i (local) {
            if (current) return;
            (0, _internal.transition_in)(notifications_1.$$.fragment, local);
            (0, _internal.transition_in)(if_block);
            current = true;
        },
        o (local) {
            (0, _internal.transition_out)(notifications_1.$$.fragment, local);
            (0, _internal.transition_out)(if_block);
            current = false;
        },
        d (detaching) {
            (0, _internal.destroy_component)(notifications_1, detaching);
            if (detaching) (0, _internal.detach)(t);
            if (detaching) (0, _internal.detach)(form_1);
            if_blocks[current_block_type_index].d();
            /*form_1_binding*/ ctx[9](null);
            mounted = false;
            dispose();
        }
    };
}
function instance($$self, $$props, $$invalidate) {
    let view = (0, _viewJs.view_of)(location.pathname);
    // `?path=` is the complete redirect target — the referring app passes
    // its own `location.pathname`, prefix and all. Never prepend to it.
    const { path } = (0, _viewJs.params_of)(location.search);
    /**
 * Switch forms without leaving a history entry: login never does (the
 * back button skips it), and the forgot state is part of the same
 * page. The query rides along so a reload keeps the landing.
 */ function go(href) {
        history.replaceState(null, "", href + location.search);
        $$invalidate(0, view = (0, _viewJs.view_of)(href));
    }
    let form;
    function getValues() {
        if (!form) return;
        return Object.fromEntries(new FormData(form).entries());
    }
    function onLogin() {
        (0, _network.fetchJson)(`/auth/login`, {
            body: getValues()
        }).then(()=>{
            // `replace` so login leaves no history entry — back goes to
            // wherever the user was before.
            location.replace(path);
        }, (0, _notifications.notifications).addError);
    }
    function onChange() {
        (0, _network.fetchJson)(`/auth/reset`, {
            body: getValues()
        }).then(()=>{
            go("/login");
            (0, _notifications.notifications).add("Password changed \u2014 sign in with the new one.");
        }, (0, _notifications.notifications).addError);
    }
    const popstate_handler = ()=>$$invalidate(0, view = (0, _viewJs.view_of)(location.pathname));
    const click_handler = ()=>go("/login");
    const click_handler_1 = ()=>go("/login/reset");
    function form_1_binding($$value) {
        (0, _internal.binding_callbacks)[$$value ? 'unshift' : 'push'](()=>{
            form = $$value;
            $$invalidate(1, form);
        });
    }
    return [
        view,
        form,
        path,
        go,
        onLogin,
        onChange,
        popstate_handler,
        click_handler,
        click_handler_1,
        form_1_binding
    ];
}
class Login extends (0, _internal.SvelteComponent) {
    constructor(options){
        super();
        (0, _internal.init)(this, options, instance, create_fragment, (0, _internal.safe_not_equal), {}, add_css);
    }
}
exports.default = Login;

},{"svelte/internal":"du7uI","@comps/Notifications.svelte":"5vaGs","/common/stores/notifications":"hY2gE","@utils/network":"dusZ3","./Invite.svelte":"gp9M9","./view.js":"6BFpC","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"5vaGs":[function(require,module,exports,__globalThis) {
/* common/comps/Notifications.svelte generated by Svelte v3.59.2 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
var _internal = require("svelte/internal");
var _cardsJs = require("./cards.js");
/**
 * The stack's own card, named at module scope so the name resolves before
 * any instance renders it: `{card: "upload"}` is what `stores/media.ts`
 * says, and the view it means is here, in the stack that draws it — never
 * in a shared store (`./cards.js`).
 */ var _uploadSvelte = require("./Upload.svelte");
var _uploadSvelteDefault = parcelHelpers.interopDefault(_uploadSvelte);
/**
 * The bottom-left stack: every notification the island put in
 * (`common/stores/notifications.ts`), newest keyed by its own id, each
 * replacing its node in place when it is said again.
 *
 * A notification whose `value` is a **shape** rather than a sentence names
 * its own renderer — but only by **name** (`card: "upload"`), resolved
 * here at render time against `./cards.js`: a shared store that imported a
 * component is what took lane 2 down (`beba0b6d`), and importing an
 * island's card *here* would drag that island's whole closure into every
 * island that mounts the stack. So the stack registers its own card (the
 * module script above), and an island registers its own
 * (`apps/kurji/Index.svelte`'s `"ingest"`). The notification's id is
 * handed to the renderer, which reads its own entry out of the store by
 * that id, because the store updates one object in place and a prop the
 * keyed `{#each}` never saw change would never re-render. Everything else
 * keeps the plain sentence it always was.
 */ var _notifications = require("../stores/notifications");
var _transition = require("svelte/transition");
function add_css(target) {
    (0, _internal.append_styles)(target, "svelte-5eq2sa", ".container.svelte-5eq2sa{position:fixed;z-index:4;left:0;bottom:calc(var(--button-icon-size) + 30px);width:10rem;gap:0.5em}.notification.svelte-5eq2sa{border-radius:5px;background:var(--selection);padding:5px}.notification.card.svelte-5eq2sa{width:max-content}.error.svelte-5eq2sa{background:#f008}");
}
function get_each_context(ctx, list, i) {
    const child_ctx = ctx.slice();
    child_ctx[1] = list[i];
    const constants_0 = (0, _cardsJs.card_of)(/*n*/ child_ctx[1].card);
    child_ctx[2] = constants_0;
    return child_ctx;
}
// (44:3) {:else}
function create_else_block(ctx) {
    let t_value = /*n*/ ctx[1].value + "";
    let t;
    return {
        c () {
            t = (0, _internal.text)(t_value);
        },
        m (target, anchor) {
            (0, _internal.insert)(target, t, anchor);
        },
        p (ctx, dirty) {
            if (dirty & /*$notifications*/ 1 && t_value !== (t_value = /*n*/ ctx[1].value + "")) (0, _internal.set_data)(t, t_value);
        },
        i: (0, _internal.noop),
        o: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(t);
        }
    };
}
// (42:3) {#if card}
function create_if_block(ctx) {
    let switch_instance;
    let switch_instance_anchor;
    let current;
    var switch_value = /*card*/ ctx[2];
    function switch_props(ctx) {
        return {
            props: {
                id: /*n*/ ctx[1].id
            }
        };
    }
    if (switch_value) switch_instance = (0, _internal.construct_svelte_component)(switch_value, switch_props(ctx));
    return {
        c () {
            if (switch_instance) (0, _internal.create_component)(switch_instance.$$.fragment);
            switch_instance_anchor = (0, _internal.empty)();
        },
        m (target, anchor) {
            if (switch_instance) (0, _internal.mount_component)(switch_instance, target, anchor);
            (0, _internal.insert)(target, switch_instance_anchor, anchor);
            current = true;
        },
        p (ctx, dirty) {
            const switch_instance_changes = {};
            if (dirty & /*$notifications*/ 1) switch_instance_changes.id = /*n*/ ctx[1].id;
            if (dirty & /*$notifications*/ 1 && switch_value !== (switch_value = /*card*/ ctx[2])) {
                if (switch_instance) {
                    (0, _internal.group_outros)();
                    const old_component = switch_instance;
                    (0, _internal.transition_out)(old_component.$$.fragment, 1, 0, ()=>{
                        (0, _internal.destroy_component)(old_component, 1);
                    });
                    (0, _internal.check_outros)();
                }
                if (switch_value) {
                    switch_instance = (0, _internal.construct_svelte_component)(switch_value, switch_props(ctx));
                    (0, _internal.create_component)(switch_instance.$$.fragment);
                    (0, _internal.transition_in)(switch_instance.$$.fragment, 1);
                    (0, _internal.mount_component)(switch_instance, switch_instance_anchor.parentNode, switch_instance_anchor);
                } else switch_instance = null;
            } else if (switch_value) switch_instance.$set(switch_instance_changes);
        },
        i (local) {
            if (current) return;
            if (switch_instance) (0, _internal.transition_in)(switch_instance.$$.fragment, local);
            current = true;
        },
        o (local) {
            if (switch_instance) (0, _internal.transition_out)(switch_instance.$$.fragment, local);
            current = false;
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(switch_instance_anchor);
            if (switch_instance) (0, _internal.destroy_component)(switch_instance, detaching);
        }
    };
}
// (39:1) {#each Object.values($notifications) as n (n.id)}
function create_each_block(key_1, ctx) {
    let div;
    let current_block_type_index;
    let if_block;
    let t;
    let div_class_value;
    let div_transition;
    let current;
    const if_block_creators = [
        create_if_block,
        create_else_block
    ];
    const if_blocks = [];
    function select_block_type(ctx, dirty) {
        if (/*card*/ ctx[2]) return 0;
        return 1;
    }
    current_block_type_index = select_block_type(ctx, -1);
    if_block = if_blocks[current_block_type_index] = if_block_creators[current_block_type_index](ctx);
    return {
        key: key_1,
        first: null,
        c () {
            div = (0, _internal.element)("div");
            if_block.c();
            t = (0, _internal.space)();
            (0, _internal.attr)(div, "class", div_class_value = "" + ((0, _internal.null_to_empty)(`notification ${ctx[1].type}`) + " svelte-5eq2sa"));
            (0, _internal.toggle_class)(div, "card", !!/*card*/ ctx[2]);
            this.first = div;
        },
        m (target, anchor) {
            (0, _internal.insert)(target, div, anchor);
            if_blocks[current_block_type_index].m(div, null);
            (0, _internal.append)(div, t);
            current = true;
        },
        p (new_ctx, dirty) {
            ctx = new_ctx;
            let previous_block_index = current_block_type_index;
            current_block_type_index = select_block_type(ctx, dirty);
            if (current_block_type_index === previous_block_index) if_blocks[current_block_type_index].p(ctx, dirty);
            else {
                (0, _internal.group_outros)();
                (0, _internal.transition_out)(if_blocks[previous_block_index], 1, 1, ()=>{
                    if_blocks[previous_block_index] = null;
                });
                (0, _internal.check_outros)();
                if_block = if_blocks[current_block_type_index];
                if (!if_block) {
                    if_block = if_blocks[current_block_type_index] = if_block_creators[current_block_type_index](ctx);
                    if_block.c();
                } else if_block.p(ctx, dirty);
                (0, _internal.transition_in)(if_block, 1);
                if_block.m(div, t);
            }
            if (!current || dirty & /*$notifications*/ 1 && div_class_value !== (div_class_value = "" + ((0, _internal.null_to_empty)(`notification ${ctx[1].type}`) + " svelte-5eq2sa"))) (0, _internal.attr)(div, "class", div_class_value);
            if (!current || dirty & /*$notifications, card_of, Object, $notifications*/ 1) (0, _internal.toggle_class)(div, "card", !!/*card*/ ctx[2]);
        },
        i (local) {
            if (current) return;
            (0, _internal.transition_in)(if_block);
            (0, _internal.add_render_callback)(()=>{
                if (!current) return;
                if (!div_transition) div_transition = (0, _internal.create_bidirectional_transition)(div, (0, _transition.slide), {}, true);
                div_transition.run(1);
            });
            current = true;
        },
        o (local) {
            (0, _internal.transition_out)(if_block);
            if (!div_transition) div_transition = (0, _internal.create_bidirectional_transition)(div, (0, _transition.slide), {}, false);
            div_transition.run(0);
            current = false;
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(div);
            if_blocks[current_block_type_index].d();
            if (detaching && div_transition) div_transition.end();
        }
    };
}
function create_fragment(ctx) {
    let div;
    let each_blocks = [];
    let each_1_lookup = new Map();
    let current;
    let each_value = Object.values(/*$notifications*/ ctx[0]);
    const get_key = (ctx)=>/*n*/ ctx[1].id;
    for(let i = 0; i < each_value.length; i += 1){
        let child_ctx = get_each_context(ctx, each_value, i);
        let key = get_key(child_ctx);
        each_1_lookup.set(key, each_blocks[i] = create_each_block(key, child_ctx));
    }
    return {
        c () {
            div = (0, _internal.element)("div");
            for(let i = 0; i < each_blocks.length; i += 1)each_blocks[i].c();
            (0, _internal.attr)(div, "class", "container fc svelte-5eq2sa");
            (0, _internal.attr)(div, "role", "status");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, div, anchor);
            for(let i = 0; i < each_blocks.length; i += 1)if (each_blocks[i]) each_blocks[i].m(div, null);
            current = true;
        },
        p (ctx, [dirty]) {
            if (dirty & /*Object, $notifications, card_of*/ 1) {
                each_value = Object.values(/*$notifications*/ ctx[0]);
                (0, _internal.group_outros)();
                each_blocks = (0, _internal.update_keyed_each)(each_blocks, dirty, get_key, 1, ctx, each_value, each_1_lookup, div, (0, _internal.outro_and_destroy_block), create_each_block, null, get_each_context);
                (0, _internal.check_outros)();
            }
        },
        i (local) {
            if (current) return;
            for(let i = 0; i < each_value.length; i += 1)(0, _internal.transition_in)(each_blocks[i]);
            current = true;
        },
        o (local) {
            for(let i = 0; i < each_blocks.length; i += 1)(0, _internal.transition_out)(each_blocks[i]);
            current = false;
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(div);
            for(let i = 0; i < each_blocks.length; i += 1)each_blocks[i].d();
        }
    };
}
(0, _cardsJs.register_card)("upload", (0, _uploadSvelteDefault.default));
function instance($$self, $$props, $$invalidate) {
    let $notifications;
    (0, _internal.component_subscribe)($$self, (0, _notifications.notifications), ($$value)=>$$invalidate(0, $notifications = $$value));
    return [
        $notifications
    ];
}
class Notifications extends (0, _internal.SvelteComponent) {
    constructor(options){
        super();
        (0, _internal.init)(this, options, instance, create_fragment, (0, _internal.safe_not_equal), {}, add_css);
    }
}
exports.default = Notifications;

},{"svelte/internal":"du7uI","./cards.js":"jRLHH","./Upload.svelte":"9RRVi","../stores/notifications":"hY2gE","svelte/transition":"jQGQp","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"jRLHH":[function(require,module,exports,__globalThis) {
/**
 * **The notification stack's card registry.** A notification names the view
 * that draws it — `{card: "upload"}` — never the view itself: a shared store
 * that imported a component is what took lane 2 down (`beba0b6d`:
 * `stores/media.ts` → `comps/Upload.svelte`, an unknown extension to the
 * lane's loader), and the same import from `Notifications.svelte` would drag
 * the owning island's whole closure into every island that mounts the stack.
 * The name is resolved here, at render time, against the cards the stacks and
 * islands themselves put in:
 *
 * - a *common* card is registered by the stack that draws it
 *   (`Notifications.svelte`'s own `upload`);
 * - an *island's* card is registered by that island
 *   (`apps/kurji/Index.svelte`'s `ingest`).
 *
 * Nothing serializes a notification (the 2026-09-23 chunk audit, §6), so a
 * name is all the seam needs.
 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "register_card", ()=>register_card);
parcelHelpers.export(exports, "card_of", ()=>card_of);
const cards = new Map();
const register_card = (name, component)=>cards.set(name, component);
const card_of = (name)=>cards.get(name);

},{"@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"fVvIk":[function(require,module,exports,__globalThis) {
exports.interopDefault = function(a) {
    return a && a.__esModule ? a : {
        default: a
    };
};
exports.defineInteropFlag = function(a) {
    Object.defineProperty(a, '__esModule', {
        value: true
    });
};
exports.exportAll = function(source, dest) {
    Object.keys(source).forEach(function(key) {
        if (key === 'default' || key === '__esModule' || Object.prototype.hasOwnProperty.call(dest, key)) return;
        Object.defineProperty(dest, key, {
            enumerable: true,
            get: function() {
                return source[key];
            }
        });
    });
    return dest;
};
exports.export = function(dest, destName, get) {
    Object.defineProperty(dest, destName, {
        enumerable: true,
        get: get
    });
};

},{}],"9RRVi":[function(require,module,exports,__globalThis) {
/* common/comps/Upload.svelte generated by Svelte v3.59.2 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
var _internal = require("svelte/internal");
var _notifications = require("@stores/notifications");
var _utils = require("@utils/utils");
var _uploads = require("@utils/uploads");
var _lanesSvelte = require("./Lanes.svelte");
var _lanesSvelteDefault = parcelHelpers.interopDefault(_lanesSvelte);
function add_css(target) {
    (0, _internal.append_styles)(target, "svelte-1yov0sf", ".upload.svelte-1yov0sf{width:20rem}.name.svelte-1yov0sf{display:block;margin:0 0 0.3em;font-weight:600}");
}
// (32:0) {#if row}
function create_if_block(ctx) {
    let div;
    let b;
    let t1;
    let lanes;
    let current;
    lanes = new (0, _lanesSvelteDefault.default)({
        props: {
            files: /*bar*/ ctx[1].files,
            bytes: /*bar*/ ctx[1].bytes
        }
    });
    return {
        c () {
            div = (0, _internal.element)("div");
            b = (0, _internal.element)("b");
            b.textContent = "Uploading";
            t1 = (0, _internal.space)();
            (0, _internal.create_component)(lanes.$$.fragment);
            (0, _internal.attr)(b, "class", "name svelte-1yov0sf");
            (0, _internal.attr)(div, "class", "upload svelte-1yov0sf");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, div, anchor);
            (0, _internal.append)(div, b);
            (0, _internal.append)(div, t1);
            (0, _internal.mount_component)(lanes, div, null);
            current = true;
        },
        p (ctx, dirty) {
            const lanes_changes = {};
            if (dirty & /*bar*/ 2) lanes_changes.files = /*bar*/ ctx[1].files;
            if (dirty & /*bar*/ 2) lanes_changes.bytes = /*bar*/ ctx[1].bytes;
            lanes.$set(lanes_changes);
        },
        i (local) {
            if (current) return;
            (0, _internal.transition_in)(lanes.$$.fragment, local);
            current = true;
        },
        o (local) {
            (0, _internal.transition_out)(lanes.$$.fragment, local);
            current = false;
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(div);
            (0, _internal.destroy_component)(lanes);
        }
    };
}
function create_fragment(ctx) {
    let if_block_anchor;
    let current;
    let if_block = /*row*/ ctx[0] && create_if_block(ctx);
    return {
        c () {
            if (if_block) if_block.c();
            if_block_anchor = (0, _internal.empty)();
        },
        m (target, anchor) {
            if (if_block) if_block.m(target, anchor);
            (0, _internal.insert)(target, if_block_anchor, anchor);
            current = true;
        },
        p (ctx, [dirty]) {
            if (/*row*/ ctx[0]) {
                if (if_block) {
                    if_block.p(ctx, dirty);
                    if (dirty & /*row*/ 1) (0, _internal.transition_in)(if_block, 1);
                } else {
                    if_block = create_if_block(ctx);
                    if_block.c();
                    (0, _internal.transition_in)(if_block, 1);
                    if_block.m(if_block_anchor.parentNode, if_block_anchor);
                }
            } else if (if_block) {
                (0, _internal.group_outros)();
                (0, _internal.transition_out)(if_block, 1, 1, ()=>{
                    if_block = null;
                });
                (0, _internal.check_outros)();
            }
        },
        i (local) {
            if (current) return;
            (0, _internal.transition_in)(if_block);
            current = true;
        },
        o (local) {
            (0, _internal.transition_out)(if_block);
            current = false;
        },
        d (detaching) {
            if (if_block) if_block.d(detaching);
            if (detaching) (0, _internal.detach)(if_block_anchor);
        }
    };
}
function instance($$self, $$props, $$invalidate) {
    let row;
    let bar;
    let $notifications;
    (0, _internal.component_subscribe)($$self, (0, _notifications.notifications), ($$value)=>$$invalidate(3, $notifications = $$value));
    let { id } = $$props;
    $$self.$$set = ($$props)=>{
        if ('id' in $$props) $$invalidate(2, id = $$props.id);
    };
    $$self.$$.update = ()=>{
        if ($$self.$$.dirty & /*$notifications, id*/ 12) $: $$invalidate(0, row = $notifications[id]?.value);
        if ($$self.$$.dirty & /*row*/ 1) $: $$invalidate(1, bar = (0, _uploads.upload_bar)(row, (0, _utils.bytes_to_pretty)));
    };
    return [
        row,
        bar,
        id,
        $notifications
    ];
}
class Upload extends (0, _internal.SvelteComponent) {
    constructor(options){
        super();
        (0, _internal.init)(this, options, instance, create_fragment, (0, _internal.safe_not_equal), {
            id: 2
        }, add_css);
    }
}
exports.default = Upload;

},{"svelte/internal":"du7uI","@stores/notifications":"hY2gE","@utils/utils":"2nyEN","@utils/uploads":"eItE5","./Lanes.svelte":"piUEI","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"hY2gE":[function(require,module,exports,__globalThis) {
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "notifications", ()=>notifications);
var _store = require("svelte/store");
let _id = 10;
const notifications = (()=>{
    let { subscribe, set, update } = (0, _store.writable)({});
    function remove(id) {
        update((v)=>{
            delete v[id];
            return v;
        });
    }
    function do_timeout(n) {
    // If timeout === 0 don't remove the notification
    }
    function add(n) {
        if (!n) return;
        if (typeof n === "string") n = {
            value: n
        };
        if (typeof n === "object") {
            if (!n.id) n.id = ++_id;
            update((v)=>{
                if (v[n.id]?.timeout) clearTimeout(v[n.id].timeout);
                n = v[n.id] = Object.assign(v[n.id] ?? {}, n);
                let timeout = typeof n.timeout === "number" ? n.timeout > 0 && n.timeout : 3000;
                if (timeout) {
                    console.log("Settting timeout for " + n.id);
                    n.timeout = setTimeout(()=>remove(n.id), timeout);
                }
                return v;
            });
        }
        return n.id;
    }
    /**
   * Update a notification, needs an id.
   * If you pass a timeout that's a num, we'll reset the clear timeout
   */ function addError(n) {
        // Whatever rejected, the person gets a sentence. A thrown TypeError
        // (offline, a bug) used to land here as an object with no `value`,
        // which rendered as an empty toast — a silent failure, the worst kind.
        if (typeof n === "string") n = {
            value: n
        };
        else if (n instanceof Error) n = {
            value: n.message || String(n)
        };
        else if (typeof n !== "object" || n === null || !("value" in n)) n = {
            value: String(n)
        };
        n.type = n.type ?? "error";
        n.timeout = n.timeout ?? 10000;
        add(n);
    }
    return {
        subscribe,
        add,
        addError,
        remove
    };
})();
exports.default = notifications;

},{"svelte/store":"d3YTh","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"2nyEN":[function(require,module,exports,__globalThis) {
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
// applyDiff lives in its own dependency-free module so it's testable in Node
parcelHelpers.export(exports, "applyDiff", ()=>(0, _diffJs.applyDiff));
parcelHelpers.export(exports, "fnv1a", ()=>(0, _diffJs.fnv1a));
parcelHelpers.export(exports, "stringToColour", ()=>stringToColour);
parcelHelpers.export(exports, "SECONDS", ()=>SECONDS);
parcelHelpers.export(exports, "fraction_digits_chunk", ()=>fraction_digits_chunk);
parcelHelpers.export(exports, "fraction_digits_samn", ()=>fraction_digits_samn);
// 31556925.445
/**
 * Turns seconds since epoch to pretty time elapsed since then
 * Something like `1s`, `1m`, etc...
 * @param {*} v
 * @returns [pretty time, millis until a change]
 */ parcelHelpers.export(exports, "passed_since_pretty", ()=>passed_since_pretty);
parcelHelpers.export(exports, "second_to_pretty", ()=>second_to_pretty);
/**
 * Turns `<n><unit>` into seconds, where unit is one of `smhdwMY`.
 * Ex `1m` -> `60`, `3d` -> `259200`. A bare number is already seconds and
 * comes back as-is, so an admin can type either.
 * If `default` is supplied, this will be returned when the string can't be parsed
 */ parcelHelpers.export(exports, "parse_seconds", ()=>parse_seconds);
/**
 *
 */ parcelHelpers.export(exports, "bytes_to_pretty", ()=>bytes_to_pretty);
/**
 * Turns `<n><unit>` into bytes, where unit is one of `b k m g t` with or
 * without the `b` and in any case. Ex `12gb` -> `12884901888`, `1.5 GB` ->
 * `1610612736`. A bare number is already bytes and comes back as-is, so a
 * keeper can type either — the sibling of `parse_seconds`, same forgiveness.
 * If `_default` is supplied, it comes back when the string can't be read.
 */ parcelHelpers.export(exports, "parse_bytes", ()=>parse_bytes);
/**
 * Turns si suffixed number into number. Ex `5k` -> `5000`
 * If `default` is supplied, this will be returned when the string can't be parsed
 */ parcelHelpers.export(exports, "parse_si_prefix", ()=>parse_si_prefix);
parcelHelpers.export(exports, "plural", ()=>plural);
parcelHelpers.export(exports, "str_insert", ()=>str_insert);
parcelHelpers.export(exports, "str_remove", ()=>str_remove);
/**
 * **A person's cached data is not the device's.** `tavla:cache` holds the
 * rooms and transcripts one signed-in person fetched and read; the next
 * person to use this browser must not open onto them (report 2026-09-28: a
 * sign-in on a shared browser showed the last person's chats — the owner's
 * ruling: *a user's data/fetch caches aren't automatically carried over to
 * the next signed in user*). Called on the way out, before the navigation,
 * while this page can still write storage.
 *
 * The next candidates, deliberately not touched in this pass:
 * `chunk/store.js`'s `user_data` and `settings` (a person's, once their
 * shape is known), and `samn/store.js`'s `period` — a device preference,
 * not a person's, and it stays.
 */ parcelHelpers.export(exports, "forget_device", ()=>forget_device);
parcelHelpers.export(exports, "logout", ()=>logout);
/**
 * Where to send someone to sign in, and back.
 *
 * `?path=` is the *complete* redirect target: login uses it verbatim, so the
 * caller passes its own pathname, base and all (see
 * `common/utils/base.test.js`). It was hand-built in ten places, half of them
 * forgetting to encode it — which is a redirect that breaks on the first `?`
 * or `#` in the path it was supposed to return you to.
 */ parcelHelpers.export(exports, "login_href", ()=>login_href);
/** Go sign in, and come back here. */ parcelHelpers.export(exports, "login", ()=>login);
parcelHelpers.export(exports, "UPLOAD_POOL", ()=>UPLOAD_POOL);
/**
 * Upload a batch of files, a few at a time.
 *
 * The batch's whole is known when its queue opens: `total` is stamped on
 * **every** `status_callback` payload — the initial one, each per-file
 * progress report, the success and the failure — so a lane drawing
 * `{done, left, failed}` can put the count against the batch's own whole
 * instead of a sum recomputed from the counters (which a second drop
 * joining the same queue runs past that plan).
 *
 * `UPLOAD_POOL` files are on the wire at once and the rest wait their turn.
 * The pool is rolling: a file that lands or fails frees its worker to take
 * the next off the queue, so the pool stays full until the queue is empty.
 * The first call creates the store and drives it; a second drop arriving
 * mid-batch pushes onto the same pile and returns, and the running pool
 * picks its files up — one batch, the plan its queue opened with.
 *
 * `left` counts the waiting files **and** the crossing ones: an in-flight
 * file is neither landed nor gone, so nothing looks finished early. With N
 * on the wire `progress` is the pool's, not one file's: `loaded` is every
 * crossing file's own bytes so far, `total` the bytes those files
 * announced. A lane drawing `landed + progress.loaded` against the batch's
 * byte plan (`uploads.js`'s `upload_row`) then only grows as files land —
 * one file's `progress` would make it jump backwards whenever a big file in
 * flight was swapped for a small one.
 *
 * `done` is in **completion** order, not submission order: a result is
 * appended as it lands. Checked before the pool: no caller zips the answers
 * against its input (`media.ts`'s `post_many` hands them to `uploaded_ids`,
 * whose fence call takes a list; `chunk/pages/Edit.svelte` pairs them by
 * the name the box kept), and a failed file leaves no result at all.
 *
 * @param {*} files The file glob array
 * @param {*} upload_callback Callback (file) => Promise
 * @param {*} status_callback Gets {result, done, left, failed, total, progress}
 * @param {*} done_callback Gets (results, failed)
 * @param {*} key
 */ parcelHelpers.export(exports, "batch_upload", ()=>batch_upload);
var _network = require("./network");
var _diffJs = require("./diff.js");
// The shared regexes, likewise (the note renderer's test wants them)
var _regexJs = require("./regex.js");
parcelHelpers.exportAll(_regexJs, exports);
const stringToColour = (str)=>{
    let hash = 0;
    str.split('').forEach((char)=>{
        hash = char.charCodeAt(0) + ((hash << 5) - hash);
    });
    let colour = '#';
    for(let i = 0; i < 3; i++){
        const value = hash >> i * 8 & 0xff;
        colour += value.toString(16).padStart(2, '0');
    }
    return colour;
};
const SECONDS = {
    s: 1,
    m: 60,
    h: 3600,
    d: 86400,
    w: 604800,
    M: 2626560,
    Y: (new Date(2070, 0) - new Date(1970, 0)) / 1000 / 100 /** As of AD 2000 */ 
};
const fraction_digits_chunk = (unit, value)=>[
        "M",
        "Y"
    ].includes(unit) && value < 10 ? 1 : 0;
const fraction_digits_samn = (unit, value)=>[
        "M",
        "Y",
        "d",
        "h",
        "m"
    ].includes(unit) ? 1 : 0;
function passed_since_pretty(v, fraction_digits = fraction_digits_chunk) {
    const secs = Number(v);
    if (!secs) return;
    let seconds = Date.now() / 1000 - secs;
    if (seconds < 1) seconds = 0;
    for (const [unit, value] of Object.entries(SECONDS).reverse())if (seconds >= value || seconds === 0 && unit === 's') {
        const v = seconds / value;
        const f_digits = fraction_digits(unit, v);
        const accuracy = Math.pow(0.1, f_digits);
        let secs_until = value * accuracy - seconds % (value * accuracy);
        if (secs_until > SECONDS.d) // To prevent overflow of the delay/interval
        secs_until = SECONDS.d;
        return [
            v.toFixed(f_digits) + " " + unit,
            secs_until * 1000
        ];
    }
}
function second_to_pretty(seconds, precision = 0) {
    for (const [unit, value] of Object.entries(SECONDS).reverse())if (Math.abs(seconds) >= value) {
        const v = seconds / value;
        const exponent = precision || ([
            "M",
            "Y"
        ].includes(unit) && v < 10 ? 1 : 0);
        return v.toFixed(exponent) + " " + unit;
    }
}
function parse_seconds(v, _default) {
    if (_default === undefined) _default = v;
    if (typeof v !== "string") return v;
    const s = v.trim();
    const match = /^(\d+(?:\.\d+)?)\s*([smhdwMY])$/.exec(s);
    if (match) {
        const n = Number(match[1]);
        const m = SECONDS[match[2]];
        if (m && Number.isFinite(n)) return Math.round(n * m);
    }
    // No unit: it's already seconds.
    const n = Number(s);
    if (s !== "" && Number.isFinite(n)) return Math.round(n);
    return _default;
}
const BYTES = {
    B: 1,
    KB: 1024,
    MB: 2 ** 20,
    GB: 2 ** 30
};
function bytes_to_pretty(bytes, precision = 0) {
    for (const [unit, value] of Object.entries(BYTES).reverse())if (Math.abs(bytes) >= value) {
        const v = bytes / value;
        const exponent = precision || (unit != "B" && v < 10 ? 1 : 0);
        return v.toFixed(exponent) + " " + unit;
    }
}
/** What a person may type for a size, in any case. `parse_bytes`'s side of
 * `bytes_to_pretty`, plus the shorthands nobody should have to spell out. */ const BYTES_IN = {
    b: 1,
    k: 1024,
    kb: 1024,
    kib: 1024,
    m: 2 ** 20,
    mb: 2 ** 20,
    mib: 2 ** 20,
    g: 2 ** 30,
    gb: 2 ** 30,
    gib: 2 ** 30,
    t: 2 ** 40,
    tb: 2 ** 40,
    tib: 2 ** 40
};
function parse_bytes(v, _default) {
    if (_default === undefined) _default = v;
    if (typeof v !== "string") return v;
    const s = v.trim();
    const match = /^(\d+(?:\.\d+)?)\s*([a-zA-Z]+)$/.exec(s);
    if (match) {
        const n = Number(match[1]);
        const m = BYTES_IN[match[2].toLowerCase()];
        if (m && Number.isFinite(n)) return Math.round(n * m);
    }
    // No unit: it's already bytes.
    const n = Number(s);
    if (s !== "" && Number.isFinite(n)) return Math.round(n);
    return _default;
}
const SI_PREFIX = {
    Y: 10 ** 24,
    Z: 10 ** 21,
    E: 10 ** 18,
    P: 10 ** 15,
    T: 10 ** 12,
    G: 10 ** 9,
    M: 10 ** 6,
    k: 1000,
    m: 0.001,
    u: 10 ** -6,
    n: 10 ** -9,
    p: 10 ** -12,
    f: 10 ** -15,
    a: 10 ** -18,
    y: 10 ** -21,
    z: 10 ** -24
};
function parse_si_prefix(v, _default) {
    if (_default === undefined) _default = v;
    if (typeof v !== "string") return v;
    let match = /(\d+)(\w*)/.exec(v);
    if (match) {
        let digit = match[1];
        let multiplier = SI_PREFIX[match[2]] || 1;
        digit = Number(digit);
        if (multiplier && !Number.isNaN(digit)) return digit * multiplier;
    }
    return _default;
}
const plural = (n, one, many = `${one}s`)=>`${n} ${n === 1 ? one : many}`;
function str_insert(source, index, string) {
    if (index > 0) return source.substring(0, index) + string + source.substr(index);
    return string + source;
}
function str_remove(source, from, to) {
    return source.substring(0, from) + source.substring(to);
}
function forget_device() {
    try {
        localStorage.removeItem("tavla:cache");
    } catch  {}
}
function logout() {
    forget_device();
    fetch(`/auth/logout`).then(()=>location.href = "/");
}
function login_href(path = location.pathname + location.search) {
    return `/login?path=${encodeURIComponent(path)}`;
}
function login() {
    location.href = login_href();
}
const UPLOAD_POOL = 3;
const UPLOADS = {};
async function batch_upload(files, upload_callback, status_callback, done_callback = ()=>{}, key = "default") {
    if (!Array.isArray(files)) return;
    let store = UPLOADS[key];
    if (!store) {
        store = UPLOADS[key] = {
            queue: [],
            done: [],
            failed: []
        };
        store.queue.push(...files);
    } else {
        // If you found a store, someone else is using it, just add to the pile and return
        store.queue.push(...files);
        return;
    }
    // The batch's whole, known when its queue opens. Every event below carries
    // it, so a lane's denominator never shrinks while a file is in flight
    // (`uploads.js`'s `upload_row`) — a late arrival joins the batch, it does
    // not re-stamp the plan.
    const total = store.queue.length;
    // What is on the wire right now: one record per crossing file, its own
    // bytes so far and the bytes it announced — the pool's half of the byte
    // lane. The records are their own objects, never the files, so one file
    // dropped twice is still two crossings.
    const crossing = new Set();
    const sum_of = (get)=>[
            ...crossing
        ].reduce((n, r)=>n + get(r), 0);
    // One shape for every event — the one `uploads.js`/`Upload.svelte` read.
    const report = (result)=>status_callback({
            result,
            done: store.done.length,
            left: store.queue.length + crossing.size,
            failed: store.failed.length,
            total,
            progress: {
                loaded: sum_of((r)=>r.loaded),
                total: sum_of((r)=>r.total)
            }
        });
    /** One file, on the wire until it lands or fails: a failure is counted
	 * and the pool carries on, never stopping the files behind it. */ const one = async (file)=>{
        const on_wire = {
            loaded: 0,
            total: 0
        };
        crossing.add(on_wire);
        try {
            // upload_callback may report per-file progress via the second argument
            let result = await upload_callback(file, (loaded, file_total)=>{
                on_wire.loaded = loaded;
                on_wire.total = file_total;
                report();
            });
            // Off the wire before the event, so the lane never counts it twice
            // — landed plus its own in-flight bytes.
            crossing.delete(on_wire);
            store.done.push(result);
            report(result);
        } catch (err) {
            crossing.delete(on_wire);
            store.failed.push(err?.toString?.() ?? "Unknown error");
            report();
        }
    };
    /** One worker of the pool: take the next file off the queue, cross it,
	 * take the next. A second drop's files are simply more queue, so the
	 * worker that frees up first picks them up. */ const worker = async ()=>{
        while(store.queue.length)await one(store.queue.splice(0, 1)[0]);
    };
    report();
    await Promise.all(Array.from({
        length: UPLOAD_POOL
    }, worker));
    done_callback(store.done, store.failed);
    delete UPLOADS[key];
    return store.done;
}

},{"./network":"dusZ3","./diff.js":"aHmvx","./regex.js":"d3n8k","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"aHmvx":[function(require,module,exports,__globalThis) {
/**
 * Diff utilities for chunk values.
 *
 * The wire format is produced by `diff_calc` in `common/src/utils.rs`:
 * `K<n>` keeps n lines, `D<n>` deletes n lines, `A<text>` inserts a line.
 * `web/tests/fixtures/diffs.json` (generated by a Rust test) pins the
 * contract between the two implementations.
 */ /**
 * FNV-1a 64-bit hash, mirrors `fnv1a` in `common/src/utils.rs`.
 * Returns a BigInt so all 64 bits survive (JSON numbers would not).
 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "fnv1a", ()=>fnv1a);
/**
 * This function applies a diff to a textarea string, moving the selection accordingly
 * @param {*} left current text
 * @param {*} diff array of changes ["K3", "D1", "AHello there"], this keeps 3 lines, and replaces the fourth by "Hello there"
 * @param {*} s [start,end] selection array, used to move selection on textarea based on changes to be made
 * @returns
 */ parcelHelpers.export(exports, "applyDiff", ()=>applyDiff);
function fnv1a(str) {
    let h = 0xcbf29ce484222325n;
    for (const b of new TextEncoder().encode(str)){
        h ^= BigInt(b);
        h = h * 0x100000001b3n & 0xffffffffffffffffn;
    }
    return h;
}
function applyDiff(left, diff, s = []) {
    const offset_to_line = (str, offset)=>str.split("\n")// Map to length of line + newline except for last line
        .map((v, i, a)=>v.length + (i + 1 === a.length ? 0 : 1)).reduce((a, v)=>{
            // If offset 0, means we've hit the end so return a; which is equvalent to a 'break;'
            if (offset == 0) return a;
            const diff = offset - v;
            if (diff < 0) {
                // Means offset is done for, signal offset exit by setting to 0
                a[1] = offset;
                offset = 0;
            } else {
                ++a[0];
                offset -= v;
            }
            return a;
        }, [
            0,
            0
        ]);
    /** Converts [line,offset] to absolute 'offset' */ const line_to_offset = (str, [line, offset])=>str.split("\n").map((v, i, a)=>v.length + (i + 1 === a.length ? 0 : 1)).reduce((a, v, i)=>{
            if (i < line) a += v;
            return a;
        }, offset);
    // Selections by [line,offset]
    let sl = s.map((v)=>offset_to_line(left, v));
    // Split text by lines; "" is zero lines, matching the server's diff::lines
    let ll = left.length ? left.split("\n") : [];
    // Current line on text
    let i = 0;
    for (let d of diff){
        let c = d[0];
        let v = d.substring(1);
        if (c === "K") i += Number(v);
        else if (c === "A") {
            // Insert v at position i
            ll.splice(i, 0, v);
            // Add 1 line to all selections > than this line
            sl.forEach((s)=>{
                if (s[0] >= i) ++s[0];
            });
            ++i;
        } else if (c === "D") {
            let lns = Number(v);
            while(lns-- > 0){
                sl.forEach((s)=>{
                    if (s[0] > i) --s[0];
                });
                ll.splice(i, 1);
            }
        }
        if (i > ll.length) break;
    }
    let right = ll.join("\n");
    let s_new = sl.map((v)=>line_to_offset(right, v));
    return [
        right,
        s_new
    ];
}

},{"@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"d3n8k":[function(require,module,exports,__globalThis) {
// The shared regexes (config/regex.toml, baked in by Parcel), in their own
// dependency-free module so the note renderer is testable in Node.
// `utils.js` re-exports them; import from either.
//
// `TITLE`, `ACCESS` and `PROPERTY` are deliberately absent: they are the note
// grammar's own regions, read by `common/src/note.rs` and
// `chunk/src/format.rs`, and **nothing in JS parses a note's text**
// (`docs/notes.md`, "One grammar, Rust once, and nothing in JS"). A baked
// pattern here would be a twin to drift from — what the web renders is the
// `body` a view carries, and what it edits is fields.
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "REGEX_IMAGE", ()=>REGEX_IMAGE);
parcelHelpers.export(exports, "REGEX_VIDEO", ()=>REGEX_VIDEO);
parcelHelpers.export(exports, "REGEX_AUDIO", ()=>REGEX_AUDIO);
parcelHelpers.export(exports, "REGEX_MEDIA", ()=>REGEX_MEDIA);
parcelHelpers.export(exports, "REGEX_CHUNK", ()=>REGEX_CHUNK);
const REGEX_IMAGE = new RegExp(`\\(image\\/(${"(?:_?[aioubdfghjklmnprstvz]{5})+"})\\)`, "g");
const REGEX_VIDEO = new RegExp(`\\(video\\/(${"(?:_?[aioubdfghjklmnprstvz]{5})+"})\\)`, "g");
const REGEX_AUDIO = new RegExp(`\\(audio\\/(${"(?:_?[aioubdfghjklmnprstvz]{5})+"})\\)`, "g");
const REGEX_MEDIA = new RegExp(`\\(media\\/(${"(?:_?[aioubdfghjklmnprstvz]{5})+"})\\)`, "g");
const REGEX_CHUNK = new RegExp(`\\(chunks?\\/(${"(?:_?[aioubdfghjklmnprstvz]{5})+"})\\)`, "g");

},{"@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"eItE5":[function(require,module,exports,__globalThis) {
/**
 * The upload card's own half (`common/stores/media.ts`'s `post_many`): what
 * one `batch_upload` progress event means as the bar's inputs, what a
 * finished batch says, which of its records a saved view may fence, and the
 * one sentence a refused fence owes. No DOM, no store, no network —
 * `node --test` holds all of it (`uploads.test.js`), and
 * `media.ts`/`Upload.svelte` are the thin shells that use it.
 *
 * The bar is the room's own language (`apps/kurji/Ingest.svelte`,
 * `docs/ingest_status.md` §4b): files on top, bytes below, each lane filling
 * left→right against its own total — the count against the batch's announced
 * whole (`batch_upload`'s `total`, stamped when the queue opens and never
 * recomputed from the counters), the bytes against the batch's sum. The run
 * card draws a box's counts and this one draws the
 * browser's own upload — both through the same two-lane shape
 * (`{frac, label}` per lane, `bar_of`'s in `apps/kurji/ingest.js`),
 * because a drop and an ingest are one wait with two voices. It also holds
 * the drop's own goodbye (`end_call`) — the door a batch that finished
 * whole knocks on, so the box's run row can turn `sent` without waiting out
 * its quiet window.
 */ /** One file's bytes, `0` when the caller couldn't say (a bare `File`
 * without `.size`, a test double) — a lane with no denominator is not a
 * crash, it is nothing landed. */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "file_bytes", ()=>file_bytes);
parcelHelpers.export(exports, "batch_bytes", ()=>batch_bytes);
parcelHelpers.export(exports, "loaded_bytes", ()=>loaded_bytes);
parcelHelpers.export(exports, "count_word", ()=>count_word);
parcelHelpers.export(exports, "pretty_bytes", ()=>pretty_bytes);
parcelHelpers.export(exports, "upload_row", ()=>upload_row);
parcelHelpers.export(exports, "upload_bar", ()=>upload_bar);
parcelHelpers.export(exports, "uploaded_line", ()=>uploaded_line);
parcelHelpers.export(exports, "uploaded_ids", ()=>uploaded_ids);
parcelHelpers.export(exports, "END_PATH", ()=>END_PATH);
parcelHelpers.export(exports, "end_call", ()=>end_call);
parcelHelpers.export(exports, "fence_line", ()=>fence_line);
const file_bytes = (v)=>{
    const n = Number((v?.file ?? v)?.size);
    return Number.isFinite(n) && n > 0 ? n : 0;
};
const batch_bytes = (files)=>(Array.isArray(files) ? files : []).reduce((n, f)=>n + file_bytes(f), 0);
const loaded_bytes = (progress)=>{
    const n = Number(progress?.loaded);
    return Number.isFinite(n) && n > 0 ? n : 0;
};
const count_word = (n)=>Number(n ?? 0).toLocaleString();
const pretty_bytes = (n, pretty)=>pretty(Number(n) || 0) ?? "0 B";
/** One lane of the bar: the fraction it fills (`0…1`) and the words at its
 * end. A batch with nothing to fill against stays empty and says the count
 * alone — never a made-up total; an over-run (a file whose size grew under
 * it, an impossible count) fills the lane and no further, so a width is
 * always the interval it says it is. */ const lane = (n, plan, word)=>plan > 0 ? {
        frac: Math.min(1, n / plan),
        label: `${word(n)} / ${word(plan)}`,
        plan: true
    } : {
        frac: 0,
        label: word(n),
        plan: false
    };
const upload_row = (event, plan = {})=>{
    const { done = 0, total, progress } = event ?? {};
    return {
        files: done,
        plan_files: Number(total) > 0 ? Number(total) : 0,
        bytes: (Number(plan.landed) > 0 ? Number(plan.landed) : 0) + loaded_bytes(progress),
        plan_bytes: Number(plan.bytes) > 0 ? Number(plan.bytes) : 0
    };
};
const upload_bar = (row, pretty)=>({
        files: lane(Number(row?.files ?? 0), Number(row?.plan_files ?? 0), count_word),
        bytes: lane(Number(row?.bytes ?? 0), Number(row?.plan_bytes ?? 0), (n)=>pretty_bytes(n, pretty))
    });
const uploaded_line = (results = [], failed = [])=>failed.length ? `Uploaded ${results.length} item(s), ${failed.length} failed.` : `Uploaded ${results.length} items successfully!`;
const uploaded_ids = (results)=>(results ?? []).map((r)=>r?.id).filter((id)=>id != null);
const END_PATH = "/kurji/ingest/end";
const end_call = (batch)=>[
        END_PATH,
        {
            method: "POST",
            headers: {
                "X-Batch": String(batch)
            },
            keepalive: true,
            quiet: true
        }
    ];
const fence_line = (asked, whys, what = "be put in this view")=>{
    const n = (whys ?? []).length;
    if (!n) return null;
    const first = whys[0] ?? "";
    const total = Math.max(Number(asked) || n, n);
    if (n < total) return `${n} of ${total} files couldn't ${what} \u{2014} ${first}`;
    return total === 1 ? `That one couldn't ${what} \u{2014} ${first}` : `${total} files are on record, but this view won't hold them \u{2014} ${first}`;
};

},{"@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"piUEI":[function(require,module,exports,__globalThis) {
/* common/comps/Lanes.svelte generated by Svelte v3.59.2 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
var _internal = require("svelte/internal");
function add_css(target) {
    (0, _internal.append_styles)(target, "svelte-es0okb", ".bar.svelte-es0okb{position:relative;height:2.6em;font-size:0.72em;font-variant-numeric:tabular-nums;border:1px solid var(--border);border-radius:3px;background:var(--background);overflow:hidden;--files-end:13ch;--bytes-end:12ch}.lane.svelte-es0okb{position:absolute;inset:0;width:var(--fill, 0%)}.lane.bytes.svelte-es0okb{background:color-mix(in srgb, var(--sc, var(--links)) 20%, transparent)}.lane.files.svelte-es0okb{background:repeating-linear-gradient(\n\t\t\t90deg,\n\t\t\tcolor-mix(in srgb, var(--sc, var(--links)) 8%, transparent) 0 2px,\n\t\t\ttransparent 2px 4px\n\t\t)}.end.svelte-es0okb{position:absolute;z-index:2;display:flex;align-items:center;height:100%;white-space:nowrap;color:var(--text-bright)}.end.files.svelte-es0okb{top:0;left:0.4em;width:var(--files-end);justify-content:flex-start}.end.bytes.svelte-es0okb{bottom:0;right:0.4em;width:var(--bytes-end);justify-content:flex-end}");
}
function create_fragment(ctx) {
    let div;
    let i0;
    let i0_style_value;
    let t0;
    let i1;
    let i1_style_value;
    let t1;
    let span0;
    let t2_value = /*files*/ ctx[0].label + "";
    let t2;
    let t3;
    let span1;
    let t4_value = /*bytes*/ ctx[1].label + "";
    let t4;
    return {
        c () {
            div = (0, _internal.element)("div");
            i0 = (0, _internal.element)("i");
            t0 = (0, _internal.space)();
            i1 = (0, _internal.element)("i");
            t1 = (0, _internal.space)();
            span0 = (0, _internal.element)("span");
            t2 = (0, _internal.text)(t2_value);
            t3 = (0, _internal.space)();
            span1 = (0, _internal.element)("span");
            t4 = (0, _internal.text)(t4_value);
            (0, _internal.attr)(i0, "class", "lane bytes svelte-es0okb");
            (0, _internal.attr)(i0, "style", i0_style_value = `--fill: ${ctx[1].frac * 100}%`);
            (0, _internal.attr)(i1, "class", "lane files svelte-es0okb");
            (0, _internal.attr)(i1, "style", i1_style_value = `--fill: ${ctx[0].frac * 100}%`);
            (0, _internal.attr)(span0, "class", "end files svelte-es0okb");
            (0, _internal.attr)(span1, "class", "end bytes svelte-es0okb");
            (0, _internal.attr)(div, "class", "bar svelte-es0okb");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, div, anchor);
            (0, _internal.append)(div, i0);
            (0, _internal.append)(div, t0);
            (0, _internal.append)(div, i1);
            (0, _internal.append)(div, t1);
            (0, _internal.append)(div, span0);
            (0, _internal.append)(span0, t2);
            (0, _internal.append)(div, t3);
            (0, _internal.append)(div, span1);
            (0, _internal.append)(span1, t4);
        },
        p (ctx, [dirty]) {
            if (dirty & /*bytes*/ 2 && i0_style_value !== (i0_style_value = `--fill: ${ctx[1].frac * 100}%`)) (0, _internal.attr)(i0, "style", i0_style_value);
            if (dirty & /*files*/ 1 && i1_style_value !== (i1_style_value = `--fill: ${ctx[0].frac * 100}%`)) (0, _internal.attr)(i1, "style", i1_style_value);
            if (dirty & /*files*/ 1 && t2_value !== (t2_value = /*files*/ ctx[0].label + "")) (0, _internal.set_data)(t2, t2_value);
            if (dirty & /*bytes*/ 2 && t4_value !== (t4_value = /*bytes*/ ctx[1].label + "")) (0, _internal.set_data)(t4, t4_value);
        },
        i: (0, _internal.noop),
        o: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(div);
        }
    };
}
function instance($$self, $$props, $$invalidate) {
    let { files = {
        frac: 0,
        label: ""
    } } = $$props;
    let { bytes = {
        frac: 0,
        label: ""
    } } = $$props;
    $$self.$$set = ($$props)=>{
        if ('files' in $$props) $$invalidate(0, files = $$props.files);
        if ('bytes' in $$props) $$invalidate(1, bytes = $$props.bytes);
    };
    return [
        files,
        bytes
    ];
}
class Lanes extends (0, _internal.SvelteComponent) {
    constructor(options){
        super();
        (0, _internal.init)(this, options, instance, create_fragment, (0, _internal.safe_not_equal), {
            files: 0,
            bytes: 1
        }, add_css);
    }
}
exports.default = Lanes;

},{"svelte/internal":"du7uI","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"jQGQp":[function(require,module,exports,__globalThis) {
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
/**
 * Animates a `blur` filter alongside an element's opacity.
 *
 * https://svelte.dev/docs/svelte-transition#blur
 * @param {Element} node
 * @param {import('./public').BlurParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "blur", ()=>blur);
/**
 * Animates the opacity of an element from 0 to the current opacity for `in` transitions and from the current opacity to 0 for `out` transitions.
 *
 * https://svelte.dev/docs/svelte-transition#fade
 * @param {Element} node
 * @param {import('./public').FadeParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "fade", ()=>fade);
/**
 * Animates the x and y positions and the opacity of an element. `in` transitions animate from the provided values, passed as parameters to the element's default values. `out` transitions animate from the element's default values to the provided values.
 *
 * https://svelte.dev/docs/svelte-transition#fly
 * @param {Element} node
 * @param {import('./public').FlyParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "fly", ()=>fly);
/**
 * Slides an element in and out.
 *
 * https://svelte.dev/docs/svelte-transition#slide
 * @param {Element} node
 * @param {import('./public').SlideParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "slide", ()=>slide);
/**
 * Animates the opacity and scale of an element. `in` transitions animate from an element's current (default) values to the provided values, passed as parameters. `out` transitions animate from the provided values to an element's default values.
 *
 * https://svelte.dev/docs/svelte-transition#scale
 * @param {Element} node
 * @param {import('./public').ScaleParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "scale", ()=>scale);
/**
 * Animates the stroke of an SVG element, like a snake in a tube. `in` transitions begin with the path invisible and draw the path to the screen over time. `out` transitions start in a visible state and gradually erase the path. `draw` only works with elements that have a `getTotalLength` method, like `<path>` and `<polyline>`.
 *
 * https://svelte.dev/docs/svelte-transition#draw
 * @param {SVGElement & { getTotalLength(): number }} node
 * @param {import('./public').DrawParams} [params]
 * @returns {import('./public').TransitionConfig}
 */ parcelHelpers.export(exports, "draw", ()=>draw);
/**
 * The `crossfade` function creates a pair of [transitions](https://svelte.dev/docs#template-syntax-element-directives-transition-fn) called `send` and `receive`. When an element is 'sent', it looks for a corresponding element being 'received', and generates a transition that transforms the element to its counterpart's position and fades it out. When an element is 'received', the reverse happens. If there is no counterpart, the `fallback` transition is used.
 *
 * https://svelte.dev/docs/svelte-transition#crossfade
 * @param {import('./public').CrossfadeParams & {
 * 	fallback?: (node: Element, params: import('./public').CrossfadeParams, intro: boolean) => import('./public').TransitionConfig;
 * }} params
 * @returns {[(node: any, params: import('./public').CrossfadeParams & { key: any; }) => () => import('./public').TransitionConfig, (node: any, params: import('./public').CrossfadeParams & { key: any; }) => () => import('./public').TransitionConfig]}
 */ parcelHelpers.export(exports, "crossfade", ()=>crossfade);
var _indexJs = require("../easing/index.js");
var _indexJs1 = require("../internal/index.js");
function blur(node, { delay = 0, duration = 400, easing = (0, _indexJs.cubicInOut), amount = 5, opacity = 0 } = {}) {
    const style = getComputedStyle(node);
    const target_opacity = +style.opacity;
    const f = style.filter === 'none' ? '' : style.filter;
    const od = target_opacity * (1 - opacity);
    const [value, unit] = (0, _indexJs1.split_css_unit)(amount);
    return {
        delay,
        duration,
        easing,
        css: (_t, u)=>`opacity: ${target_opacity - od * u}; filter: ${f} blur(${u * value}${unit});`
    };
}
function fade(node, { delay = 0, duration = 400, easing = (0, _indexJs.linear) } = {}) {
    const o = +getComputedStyle(node).opacity;
    return {
        delay,
        duration,
        easing,
        css: (t)=>`opacity: ${t * o}`
    };
}
function fly(node, { delay = 0, duration = 400, easing = (0, _indexJs.cubicOut), x = 0, y = 0, opacity = 0 } = {}) {
    const style = getComputedStyle(node);
    const target_opacity = +style.opacity;
    const transform = style.transform === 'none' ? '' : style.transform;
    const od = target_opacity * (1 - opacity);
    const [xValue, xUnit] = (0, _indexJs1.split_css_unit)(x);
    const [yValue, yUnit] = (0, _indexJs1.split_css_unit)(y);
    return {
        delay,
        duration,
        easing,
        css: (t, u)=>`
			transform: ${transform} translate(${(1 - t) * xValue}${xUnit}, ${(1 - t) * yValue}${yUnit});
			opacity: ${target_opacity - od * u}`
    };
}
function slide(node, { delay = 0, duration = 400, easing = (0, _indexJs.cubicOut), axis = 'y' } = {}) {
    const style = getComputedStyle(node);
    const opacity = +style.opacity;
    const primary_property = axis === 'y' ? 'height' : 'width';
    const primary_property_value = parseFloat(style[primary_property]);
    const secondary_properties = axis === 'y' ? [
        'top',
        'bottom'
    ] : [
        'left',
        'right'
    ];
    const capitalized_secondary_properties = secondary_properties.map((e)=>`${e[0].toUpperCase()}${e.slice(1)}`);
    const padding_start_value = parseFloat(style[`padding${capitalized_secondary_properties[0]}`]);
    const padding_end_value = parseFloat(style[`padding${capitalized_secondary_properties[1]}`]);
    const margin_start_value = parseFloat(style[`margin${capitalized_secondary_properties[0]}`]);
    const margin_end_value = parseFloat(style[`margin${capitalized_secondary_properties[1]}`]);
    const border_width_start_value = parseFloat(style[`border${capitalized_secondary_properties[0]}Width`]);
    const border_width_end_value = parseFloat(style[`border${capitalized_secondary_properties[1]}Width`]);
    return {
        delay,
        duration,
        easing,
        css: (t)=>'overflow: hidden;' + `opacity: ${Math.min(t * 20, 1) * opacity};` + `${primary_property}: ${t * primary_property_value}px;` + `padding-${secondary_properties[0]}: ${t * padding_start_value}px;` + `padding-${secondary_properties[1]}: ${t * padding_end_value}px;` + `margin-${secondary_properties[0]}: ${t * margin_start_value}px;` + `margin-${secondary_properties[1]}: ${t * margin_end_value}px;` + `border-${secondary_properties[0]}-width: ${t * border_width_start_value}px;` + `border-${secondary_properties[1]}-width: ${t * border_width_end_value}px;`
    };
}
function scale(node, { delay = 0, duration = 400, easing = (0, _indexJs.cubicOut), start = 0, opacity = 0 } = {}) {
    const style = getComputedStyle(node);
    const target_opacity = +style.opacity;
    const transform = style.transform === 'none' ? '' : style.transform;
    const sd = 1 - start;
    const od = target_opacity * (1 - opacity);
    return {
        delay,
        duration,
        easing,
        css: (_t, u)=>`
			transform: ${transform} scale(${1 - sd * u});
			opacity: ${target_opacity - od * u}
		`
    };
}
function draw(node, { delay = 0, speed, duration, easing = (0, _indexJs.cubicInOut) } = {}) {
    let len = node.getTotalLength();
    const style = getComputedStyle(node);
    if (style.strokeLinecap !== 'butt') len += parseInt(style.strokeWidth);
    if (duration === undefined) {
        if (speed === undefined) duration = 800;
        else duration = len / speed;
    } else if (typeof duration === 'function') duration = duration(len);
    return {
        delay,
        duration,
        easing,
        css: (_, u)=>`
			stroke-dasharray: ${len};
			stroke-dashoffset: ${u * len};
		`
    };
}
function crossfade({ fallback, ...defaults }) {
    /** @type {Map<any, Element>} */ const to_receive = new Map();
    /** @type {Map<any, Element>} */ const to_send = new Map();
    /**
	 * @param {Element} from_node
	 * @param {Element} node
	 * @param {import('./public').CrossfadeParams} params
	 * @returns {import('./public').TransitionConfig}
	 */ function crossfade(from_node, node, params) {
        const { delay = 0, duration = (d)=>Math.sqrt(d) * 30, easing = (0, _indexJs.cubicOut) } = (0, _indexJs1.assign)((0, _indexJs1.assign)({}, defaults), params);
        const from = from_node.getBoundingClientRect();
        const to = node.getBoundingClientRect();
        const dx = from.left - to.left;
        const dy = from.top - to.top;
        const dw = from.width / to.width;
        const dh = from.height / to.height;
        const d = Math.sqrt(dx * dx + dy * dy);
        const style = getComputedStyle(node);
        const transform = style.transform === 'none' ? '' : style.transform;
        const opacity = +style.opacity;
        return {
            delay,
            duration: (0, _indexJs1.is_function)(duration) ? duration(d) : duration,
            easing,
            css: (t, u)=>`
				opacity: ${t * opacity};
				transform-origin: top left;
				transform: ${transform} translate(${u * dx}px,${u * dy}px) scale(${t + (1 - t) * dw}, ${t + (1 - t) * dh});
			`
        };
    }
    /**
	 * @param {Map<any, Element>} items
	 * @param {Map<any, Element>} counterparts
	 * @param {boolean} intro
	 * @returns {(node: any, params: import('./public').CrossfadeParams & { key: any; }) => () => import('./public').TransitionConfig}
	 */ function transition(items, counterparts, intro) {
        return (node, params)=>{
            items.set(params.key, node);
            return ()=>{
                if (counterparts.has(params.key)) {
                    const other_node = counterparts.get(params.key);
                    counterparts.delete(params.key);
                    return crossfade(other_node, node, params);
                }
                // if the node is disappearing altogether
                // (i.e. wasn't claimed by the other list)
                // then we need to supply an outro
                items.delete(params.key);
                return fallback && fallback(node, params, intro);
            };
        };
    }
    return [
        transition(to_send, to_receive, false),
        transition(to_receive, to_send, true)
    ];
}

},{"../easing/index.js":"7tHjC","../internal/index.js":"du7uI","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"7tHjC":[function(require,module,exports,__globalThis) {
/*
Adapted from https://github.com/mattdesl
Distributed under MIT License https://github.com/mattdesl/eases/blob/master/LICENSE.md
*/ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "linear", ()=>(0, _indexJs.identity));
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "backInOut", ()=>backInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "backIn", ()=>backIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "backOut", ()=>backOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "bounceOut", ()=>bounceOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "bounceInOut", ()=>bounceInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "bounceIn", ()=>bounceIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "circInOut", ()=>circInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "circIn", ()=>circIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "circOut", ()=>circOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "cubicInOut", ()=>cubicInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "cubicIn", ()=>cubicIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "cubicOut", ()=>cubicOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "elasticInOut", ()=>elasticInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "elasticIn", ()=>elasticIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "elasticOut", ()=>elasticOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "expoInOut", ()=>expoInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "expoIn", ()=>expoIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "expoOut", ()=>expoOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quadInOut", ()=>quadInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quadIn", ()=>quadIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quadOut", ()=>quadOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quartInOut", ()=>quartInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quartIn", ()=>quartIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quartOut", ()=>quartOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quintInOut", ()=>quintInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quintIn", ()=>quintIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "quintOut", ()=>quintOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "sineInOut", ()=>sineInOut);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "sineIn", ()=>sineIn);
/**
 * https://svelte.dev/docs/svelte-easing
 * @param {number} t
 * @returns {number}
 */ parcelHelpers.export(exports, "sineOut", ()=>sineOut);
var _indexJs = require("../internal/index.js");
function backInOut(t) {
    const s = 2.5949095;
    if ((t *= 2) < 1) return 0.5 * (t * t * ((s + 1) * t - s));
    return 0.5 * ((t -= 2) * t * ((s + 1) * t + s) + 2);
}
function backIn(t) {
    const s = 1.70158;
    return t * t * ((s + 1) * t - s);
}
function backOut(t) {
    const s = 1.70158;
    return --t * t * ((s + 1) * t + s) + 1;
}
function bounceOut(t) {
    const a = 4.0 / 11.0;
    const b = 8.0 / 11.0;
    const c = 0.9;
    const ca = 4356.0 / 361.0;
    const cb = 35442.0 / 1805.0;
    const cc = 16061.0 / 1805.0;
    const t2 = t * t;
    return t < a ? 7.5625 * t2 : t < b ? 9.075 * t2 - 9.9 * t + 3.4 : t < c ? ca * t2 - cb * t + cc : 10.8 * t * t - 20.52 * t + 10.72;
}
function bounceInOut(t) {
    return t < 0.5 ? 0.5 * (1.0 - bounceOut(1.0 - t * 2.0)) : 0.5 * bounceOut(t * 2.0 - 1.0) + 0.5;
}
function bounceIn(t) {
    return 1.0 - bounceOut(1.0 - t);
}
function circInOut(t) {
    if ((t *= 2) < 1) return -0.5 * (Math.sqrt(1 - t * t) - 1);
    return 0.5 * (Math.sqrt(1 - (t -= 2) * t) + 1);
}
function circIn(t) {
    return 1.0 - Math.sqrt(1.0 - t * t);
}
function circOut(t) {
    return Math.sqrt(1 - --t * t);
}
function cubicInOut(t) {
    return t < 0.5 ? 4.0 * t * t * t : 0.5 * Math.pow(2.0 * t - 2.0, 3.0) + 1.0;
}
function cubicIn(t) {
    return t * t * t;
}
function cubicOut(t) {
    const f = t - 1.0;
    return f * f * f + 1.0;
}
function elasticInOut(t) {
    return t < 0.5 ? 0.5 * Math.sin(13 * Math.PI / 2 * 2.0 * t) * Math.pow(2.0, 10.0 * (2.0 * t - 1.0)) : 0.5 * Math.sin(-13 * Math.PI / 2 * (2.0 * t - 1.0 + 1.0)) * Math.pow(2.0, -10 * (2.0 * t - 1.0)) + 1.0;
}
function elasticIn(t) {
    return Math.sin(13.0 * t * Math.PI / 2) * Math.pow(2.0, 10.0 * (t - 1.0));
}
function elasticOut(t) {
    return Math.sin(-13 * (t + 1.0) * Math.PI / 2) * Math.pow(2.0, -10 * t) + 1.0;
}
function expoInOut(t) {
    return t === 0.0 || t === 1.0 ? t : t < 0.5 ? 0.5 * Math.pow(2.0, 20.0 * t - 10.0) : -0.5 * Math.pow(2.0, 10.0 - t * 20.0) + 1.0;
}
function expoIn(t) {
    return t === 0.0 ? t : Math.pow(2.0, 10.0 * (t - 1.0));
}
function expoOut(t) {
    return t === 1.0 ? t : 1.0 - Math.pow(2.0, -10 * t);
}
function quadInOut(t) {
    t /= 0.5;
    if (t < 1) return 0.5 * t * t;
    t--;
    return -0.5 * (t * (t - 2) - 1);
}
function quadIn(t) {
    return t * t;
}
function quadOut(t) {
    return -t * (t - 2.0);
}
function quartInOut(t) {
    return t < 0.5 ? 8 * Math.pow(t, 4.0) : -8 * Math.pow(t - 1.0, 4.0) + 1.0;
}
function quartIn(t) {
    return Math.pow(t, 4.0);
}
function quartOut(t) {
    return Math.pow(t - 1.0, 3.0) * (1.0 - t) + 1.0;
}
function quintInOut(t) {
    if ((t *= 2) < 1) return 0.5 * t * t * t * t * t;
    return 0.5 * ((t -= 2) * t * t * t * t + 2);
}
function quintIn(t) {
    return t * t * t * t * t;
}
function quintOut(t) {
    return --t * t * t * t * t + 1;
}
function sineInOut(t) {
    return -0.5 * (Math.cos(Math.PI * t) - 1);
}
function sineIn(t) {
    const v = Math.cos(t * Math.PI * 0.5);
    if (Math.abs(v) < 1e-14) return 1;
    else return 1 - v;
}
function sineOut(t) {
    return Math.sin(t * Math.PI / 2);
}

},{"../internal/index.js":"du7uI","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"gp9M9":[function(require,module,exports,__globalThis) {
/* apps/login/Invite.svelte generated by Svelte v3.59.2 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
var _internal = require("svelte/internal");
var _notifications = require("@stores/notifications");
var _network = require("@utils/network");
function add_css(target) {
    (0, _internal.append_styles)(target, "svelte-13iysf9", ".invite.svelte-13iysf9.svelte-13iysf9{gap:1em}.invite.svelte-13iysf9>.svelte-13iysf9{margin:0}h2.svelte-13iysf9.svelte-13iysf9{text-align:center}");
}
// (110:1) {:else}
function create_else_block_1(ctx) {
    let p;
    return {
        c () {
            p = (0, _internal.element)("p");
            p.textContent = "Checking the link\u2026";
            (0, _internal.attr)(p, "class", "svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, p, anchor);
        },
        p: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(p);
        }
    };
}
// (61:18) 
function create_if_block_1(ctx) {
    let t0;
    let t1;
    let input0;
    let input0_pattern_value;
    let t2;
    let span0;
    let t4;
    let input1;
    let t5;
    let span1;
    let t7;
    let button;
    let t8_value = /*invite*/ (ctx[3].kind === "reset" ? "Set password" : "Join") + "";
    let t8;
    let button_disabled_value;
    let mounted;
    let dispose;
    function select_block_type_1(ctx, dirty) {
        if (/*invite*/ ctx[3].kind === "reset") return create_if_block_3;
        return create_else_block;
    }
    let current_block_type = select_block_type_1(ctx, -1);
    let if_block0 = current_block_type(ctx);
    let if_block1 = /*invite*/ ctx[3].kind !== "reset" && !/*invite*/ ctx[3].user && create_if_block_2(ctx);
    return {
        c () {
            if_block0.c();
            t0 = (0, _internal.space)();
            if (if_block1) if_block1.c();
            t1 = (0, _internal.space)();
            input0 = (0, _internal.element)("input");
            t2 = (0, _internal.space)();
            span0 = (0, _internal.element)("span");
            span0.textContent = `${"Minimum 6, max 64"}`;
            t4 = (0, _internal.space)();
            input1 = (0, _internal.element)("input");
            t5 = (0, _internal.space)();
            span1 = (0, _internal.element)("span");
            span1.textContent = "Doesn't match";
            t7 = (0, _internal.space)();
            button = (0, _internal.element)("button");
            t8 = (0, _internal.text)(t8_value);
            (0, _internal.attr)(input0, "type", "password");
            (0, _internal.attr)(input0, "pattern", input0_pattern_value = "^.{6,64}$");
            (0, _internal.attr)(input0, "aria-label", "Password");
            (0, _internal.attr)(input0, "autocomplete", "new-password");
            (0, _internal.attr)(input0, "placeholder", "Password \uD83D\uDD11");
            (0, _internal.attr)(input0, "class", "svelte-13iysf9");
            (0, _internal.attr)(span0, "class", "error-hint svelte-13iysf9");
            (0, _internal.attr)(input1, "type", "password");
            (0, _internal.attr)(input1, "aria-label", "Password again");
            (0, _internal.attr)(input1, "autocomplete", "new-password");
            (0, _internal.attr)(input1, "placeholder", "Password again \uD83D\uDD10");
            (0, _internal.attr)(input1, "class", "svelte-13iysf9");
            (0, _internal.attr)(span1, "class", "error-hint svelte-13iysf9");
            (0, _internal.attr)(button, "type", "submit");
            button.disabled = button_disabled_value = /*busy*/ ctx[6] || !/*pass*/ ctx[0] || /*pass*/ ctx[0] !== /*again*/ ctx[1];
            (0, _internal.attr)(button, "class", "svelte-13iysf9");
        },
        m (target, anchor) {
            if_block0.m(target, anchor);
            (0, _internal.insert)(target, t0, anchor);
            if (if_block1) if_block1.m(target, anchor);
            (0, _internal.insert)(target, t1, anchor);
            (0, _internal.insert)(target, input0, anchor);
            (0, _internal.set_input_value)(input0, /*pass*/ ctx[0]);
            (0, _internal.insert)(target, t2, anchor);
            (0, _internal.insert)(target, span0, anchor);
            (0, _internal.insert)(target, t4, anchor);
            (0, _internal.insert)(target, input1, anchor);
            (0, _internal.set_input_value)(input1, /*again*/ ctx[1]);
            /*input1_binding*/ ctx[12](input1);
            (0, _internal.insert)(target, t5, anchor);
            (0, _internal.insert)(target, span1, anchor);
            (0, _internal.insert)(target, t7, anchor);
            (0, _internal.insert)(target, button, anchor);
            (0, _internal.append)(button, t8);
            if (!mounted) {
                dispose = [
                    (0, _internal.listen)(input0, "input", /*input0_input_handler*/ ctx[10]),
                    (0, _internal.listen)(input1, "input", /*input1_input_handler*/ ctx[11]),
                    (0, _internal.listen)(button, "click", (0, _internal.prevent_default)(/*accept*/ ctx[7]))
                ];
                mounted = true;
            }
        },
        p (ctx, dirty) {
            if (current_block_type === (current_block_type = select_block_type_1(ctx, dirty)) && if_block0) if_block0.p(ctx, dirty);
            else {
                if_block0.d(1);
                if_block0 = current_block_type(ctx);
                if (if_block0) {
                    if_block0.c();
                    if_block0.m(t0.parentNode, t0);
                }
            }
            if (/*invite*/ ctx[3].kind !== "reset" && !/*invite*/ ctx[3].user) {
                if (if_block1) if_block1.p(ctx, dirty);
                else {
                    if_block1 = create_if_block_2(ctx);
                    if_block1.c();
                    if_block1.m(t1.parentNode, t1);
                }
            } else if (if_block1) {
                if_block1.d(1);
                if_block1 = null;
            }
            if (dirty & /*pass*/ 1 && input0.value !== /*pass*/ ctx[0]) (0, _internal.set_input_value)(input0, /*pass*/ ctx[0]);
            if (dirty & /*again*/ 2 && input1.value !== /*again*/ ctx[1]) (0, _internal.set_input_value)(input1, /*again*/ ctx[1]);
            if (dirty & /*invite*/ 8 && t8_value !== (t8_value = /*invite*/ (ctx[3].kind === "reset" ? "Set password" : "Join") + "")) (0, _internal.set_data)(t8, t8_value);
            if (dirty & /*busy, pass, again*/ 67 && button_disabled_value !== (button_disabled_value = /*busy*/ ctx[6] || !/*pass*/ ctx[0] || /*pass*/ ctx[0] !== /*again*/ ctx[1])) button.disabled = button_disabled_value;
        },
        d (detaching) {
            if_block0.d(detaching);
            if (detaching) (0, _internal.detach)(t0);
            if (if_block1) if_block1.d(detaching);
            if (detaching) (0, _internal.detach)(t1);
            if (detaching) (0, _internal.detach)(input0);
            if (detaching) (0, _internal.detach)(t2);
            if (detaching) (0, _internal.detach)(span0);
            if (detaching) (0, _internal.detach)(t4);
            if (detaching) (0, _internal.detach)(input1);
            /*input1_binding*/ ctx[12](null);
            if (detaching) (0, _internal.detach)(t5);
            if (detaching) (0, _internal.detach)(span1);
            if (detaching) (0, _internal.detach)(t7);
            if (detaching) (0, _internal.detach)(button);
            mounted = false;
            (0, _internal.run_all)(dispose);
        }
    };
}
// (58:1) {#if error}
function create_if_block(ctx) {
    let h2;
    let t1;
    let p;
    let t2;
    return {
        c () {
            h2 = (0, _internal.element)("h2");
            h2.textContent = "Hm.";
            t1 = (0, _internal.space)();
            p = (0, _internal.element)("p");
            t2 = (0, _internal.text)(/*error*/ ctx[4]);
            (0, _internal.attr)(h2, "class", "svelte-13iysf9");
            (0, _internal.attr)(p, "class", "svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, h2, anchor);
            (0, _internal.insert)(target, t1, anchor);
            (0, _internal.insert)(target, p, anchor);
            (0, _internal.append)(p, t2);
        },
        p (ctx, dirty) {
            if (dirty & /*error*/ 16) (0, _internal.set_data)(t2, /*error*/ ctx[4]);
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(h2);
            if (detaching) (0, _internal.detach)(t1);
            if (detaching) (0, _internal.detach)(p);
        }
    };
}
// (68:2) {:else}
function create_else_block(ctx) {
    let h2;
    let t0;
    let t1_value = /*invite*/ (ctx[3].user ? `, ${ctx[3].user}` : "") + "";
    let t1;
    let t2;
    let t3;
    let p;
    return {
        c () {
            h2 = (0, _internal.element)("h2");
            t0 = (0, _internal.text)("Welcome");
            t1 = (0, _internal.text)(t1_value);
            t2 = (0, _internal.text)(" \uD83D\uDC4B");
            t3 = (0, _internal.space)();
            p = (0, _internal.element)("p");
            p.textContent = "Pick a password and you're in. That's the whole thing.";
            (0, _internal.attr)(h2, "class", "svelte-13iysf9");
            (0, _internal.attr)(p, "class", "svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, h2, anchor);
            (0, _internal.append)(h2, t0);
            (0, _internal.append)(h2, t1);
            (0, _internal.append)(h2, t2);
            (0, _internal.insert)(target, t3, anchor);
            (0, _internal.insert)(target, p, anchor);
        },
        p (ctx, dirty) {
            if (dirty & /*invite*/ 8 && t1_value !== (t1_value = /*invite*/ (ctx[3].user ? `, ${ctx[3].user}` : "") + "")) (0, _internal.set_data)(t1, t1_value);
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(h2);
            if (detaching) (0, _internal.detach)(t3);
            if (detaching) (0, _internal.detach)(p);
        }
    };
}
// (62:2) {#if invite.kind === "reset"}
function create_if_block_3(ctx) {
    let h2;
    let t1;
    let p;
    let t2;
    let code;
    let t3_value = /*invite*/ ctx[3].user + "";
    let t3;
    let t4;
    return {
        c () {
            h2 = (0, _internal.element)("h2");
            h2.textContent = "New password";
            t1 = (0, _internal.space)();
            p = (0, _internal.element)("p");
            t2 = (0, _internal.text)("Pick one for ");
            code = (0, _internal.element)("code");
            t3 = (0, _internal.text)(t3_value);
            t4 = (0, _internal.text)(". Nobody else sees it, not\n\t\t\t\teven the admin who sent this.");
            (0, _internal.attr)(h2, "class", "svelte-13iysf9");
            (0, _internal.attr)(p, "class", "svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, h2, anchor);
            (0, _internal.insert)(target, t1, anchor);
            (0, _internal.insert)(target, p, anchor);
            (0, _internal.append)(p, t2);
            (0, _internal.append)(p, code);
            (0, _internal.append)(code, t3);
            (0, _internal.append)(p, t4);
        },
        p (ctx, dirty) {
            if (dirty & /*invite*/ 8 && t3_value !== (t3_value = /*invite*/ ctx[3].user + "")) (0, _internal.set_data)(t3, t3_value);
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(h2);
            if (detaching) (0, _internal.detach)(t1);
            if (detaching) (0, _internal.detach)(p);
        }
    };
}
// (73:2) {#if invite.kind !== "reset" && !invite.user}
function create_if_block_2(ctx) {
    let input;
    let input_pattern_value;
    let t0;
    let span;
    let mounted;
    let dispose;
    return {
        c () {
            input = (0, _internal.element)("input");
            t0 = (0, _internal.space)();
            span = (0, _internal.element)("span");
            span.textContent = `${"Lowercase, underscore, and digits only, min 3, max 10"}`;
            (0, _internal.attr)(input, "pattern", input_pattern_value = "^[a-z0-9_]{3,10}$");
            (0, _internal.attr)(input, "aria-label", "Username");
            (0, _internal.attr)(input, "autocomplete", "username");
            (0, _internal.attr)(input, "placeholder", "Pick a username \uD83D\uDE42");
            (0, _internal.attr)(input, "class", "svelte-13iysf9");
            (0, _internal.attr)(span, "class", "error-hint svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, input, anchor);
            (0, _internal.set_input_value)(input, /*user*/ ctx[5]);
            (0, _internal.insert)(target, t0, anchor);
            (0, _internal.insert)(target, span, anchor);
            if (!mounted) {
                dispose = (0, _internal.listen)(input, "input", /*input_input_handler*/ ctx[9]);
                mounted = true;
            }
        },
        p (ctx, dirty) {
            if (dirty & /*user*/ 32 && input.value !== /*user*/ ctx[5]) (0, _internal.set_input_value)(input, /*user*/ ctx[5]);
        },
        d (detaching) {
            if (detaching) (0, _internal.detach)(input);
            if (detaching) (0, _internal.detach)(t0);
            if (detaching) (0, _internal.detach)(span);
            mounted = false;
            dispose();
        }
    };
}
function create_fragment(ctx) {
    let div;
    function select_block_type(ctx, dirty) {
        if (/*error*/ ctx[4]) return create_if_block;
        if (/*invite*/ ctx[3]) return create_if_block_1;
        return create_else_block_1;
    }
    let current_block_type = select_block_type(ctx, -1);
    let if_block = current_block_type(ctx);
    return {
        c () {
            div = (0, _internal.element)("div");
            if_block.c();
            (0, _internal.attr)(div, "class", "fc invite svelte-13iysf9");
        },
        m (target, anchor) {
            (0, _internal.insert)(target, div, anchor);
            if_block.m(div, null);
        },
        p (ctx, [dirty]) {
            if (current_block_type === (current_block_type = select_block_type(ctx, dirty)) && if_block) if_block.p(ctx, dirty);
            else {
                if_block.d(1);
                if_block = current_block_type(ctx);
                if (if_block) {
                    if_block.c();
                    if_block.m(div, null);
                }
            }
        },
        i: (0, _internal.noop),
        o: (0, _internal.noop),
        d (detaching) {
            if (detaching) (0, _internal.detach)(div);
            if_block.d();
        }
    };
}
function instance($$self, $$props, $$invalidate) {
    let { path = "/" } = $$props;
    const params = new URLSearchParams(window.location.search);
    const id = params.get("i");
    const secret = params.get("s");
    let invite;
    let error;
    let user = "";
    let pass = "";
    let again = "";
    let again_el;
    let busy = false;
    if (id && secret) (0, _network.fetchE)(`/auth/invite`, {
        query: {
            i: id,
            s: secret
        }
    }).then((v)=>v.json()).then((v)=>{
        $$invalidate(3, invite = v);
        $$invalidate(5, user = v.user || "");
    }).catch(()=>$$invalidate(4, error = "This link doesn't work anymore. It may have been used already, or it expired. Ask for a new one."));
    else error = "This link is missing its invite. Ask for a new one.";
    function accept() {
        $$invalidate(6, busy = true);
        (0, _network.fetchJson)(`/auth/invite`, {
            body: {
                id,
                secret,
                user: user.trim(),
                pass
            }
        }).then(()=>{
            // Same cookie /login writes, so the same landing rule applies.
            // `replace` keeps /invite out of history (see Login.svelte).
            location.replace(path);
        }, (err)=>{
            $$invalidate(6, busy = false);
            (0, _notifications.notifications).addError(err);
        });
    }
    function input_input_handler() {
        user = this.value;
        $$invalidate(5, user);
    }
    function input0_input_handler() {
        pass = this.value;
        $$invalidate(0, pass);
    }
    function input1_input_handler() {
        again = this.value;
        $$invalidate(1, again);
    }
    function input1_binding($$value) {
        (0, _internal.binding_callbacks)[$$value ? 'unshift' : 'push'](()=>{
            again_el = $$value;
            $$invalidate(2, again_el);
        });
    }
    $$self.$$set = ($$props)=>{
        if ('path' in $$props) $$invalidate(8, path = $$props.path);
    };
    $$self.$$.update = ()=>{
        if ($$self.$$.dirty & /*again_el, again, pass*/ 7) // Reactive so editing *either* field revalidates, not just `again`.
        $: again_el?.setCustomValidity(again && again !== pass ? "Doesn't match" : "");
    };
    return [
        pass,
        again,
        again_el,
        invite,
        error,
        user,
        busy,
        accept,
        path,
        input_input_handler,
        input0_input_handler,
        input1_input_handler,
        input1_binding
    ];
}
class Invite extends (0, _internal.SvelteComponent) {
    constructor(options){
        super();
        (0, _internal.init)(this, options, instance, create_fragment, (0, _internal.safe_not_equal), {
            path: 8
        }, add_css);
    }
}
exports.default = Invite;

},{"svelte/internal":"du7uI","@stores/notifications":"hY2gE","@utils/network":"dusZ3","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"6BFpC":[function(require,module,exports,__globalThis) {
/**
 * The threshold's map: which form `/login` shows for a URL, and where it
 * sends you once you're through. Pure — no `window` — so the map is
 * tested, not guessed (`view.test.js`).
 *
 * Three views, one page, no router:
 * - `login`  — the sign-in form; the default, and anything unknown.
 * - `forgot` — `/login/reset`: the one true sentence (ask an admin for a
 *              reset link — it opens here) and, for someone who still
 *              knows the old password, the change form. The old Reset
 *              tab's URL, so a bookmark still lands.
 * - `invite` — `/login/invite?i=&s=`: a link with a token. Enrollment,
 *              or an admin-minted reset link — which is the
 *              new-password-only form, no old password asked
 *              (`Invite.svelte` switches on the invite's kind).
 */ /** Only ever land on an internal path — no protocol, no `//`, no nothing. */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "safe_path", ()=>safe_path);
/** The view a pathname shows. Trailing slashes don't count. */ parcelHelpers.export(exports, "view_of", ()=>view_of);
/**
 * What the query carries: the landing (`?path=`, the *complete* redirect
 * target — the referrer's own pathname, prefix and all; never prepend to
 * it) and an invite link's token (`?i=&s=`).
 */ parcelHelpers.export(exports, "params_of", ()=>params_of);
function safe_path(p) {
    if (!p || !p.startsWith("/") || p.startsWith("//")) return "/";
    return p;
}
function view_of(pathname) {
    const p = (pathname || "").replace(/\/+$/, "");
    if (p.endsWith("/invite")) return "invite";
    if (p.endsWith("/reset")) return "forgot";
    return "login";
}
function params_of(search) {
    const q = new URLSearchParams(search || "");
    return {
        path: safe_path(q.get("path")),
        id: q.get("i"),
        secret: q.get("s")
    };
}

},{"@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}]},["90ej3","d2ME4"], "d2ME4", "parcelRequire0086", {})

//# sourceMappingURL=login.af13bb2d.js.map
