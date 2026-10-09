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
})({"hQP4I":[function(require,module,exports,__globalThis) {
var global = arguments[3];
var HMR_HOST = null;
var HMR_PORT = 1234;
var HMR_SERVER_PORT = 1234;
var HMR_SECURE = false;
var HMR_ENV_HASH = "9df9613331df6fc8";
var HMR_USE_SSE = false;
module.bundle.HMR_BUNDLE_ID = "66da77c42e04064d";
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

},{}],"d3YTh":[function(require,module,exports,__globalThis) {
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
/**
 * Creates a `Readable` store that allows reading by subscription.
 *
 * https://svelte.dev/docs/svelte-store#readable
 * @template T
 * @param {T} [value] initial value
 * @param {import('./public.js').StartStopNotifier<T>} [start]
 * @returns {import('./public.js').Readable<T>}
 */ parcelHelpers.export(exports, "readable", ()=>readable);
/**
 * Create a `Writable` store that allows both updating and reading by subscription.
 *
 * https://svelte.dev/docs/svelte-store#writable
 * @template T
 * @param {T} [value] initial value
 * @param {import('./public.js').StartStopNotifier<T>} [start]
 * @returns {import('./public.js').Writable<T>}
 */ parcelHelpers.export(exports, "writable", ()=>writable);
/**
 * Derived value store by synchronizing one or more readable stores and
 * applying an aggregation function over its input values.
 *
 * https://svelte.dev/docs/svelte-store#derived
 * @template {import('./private.js').Stores} S
 * @template T
 * @overload
 * @param {S} stores - input stores
 * @param {(values: import('./private.js').StoresValues<S>, set: (value: T) => void, update: (fn: import('./public.js').Updater<T>) => void) => import('./public.js').Unsubscriber | void} fn - function callback that aggregates the values
 * @param {T} [initial_value] - initial value
 * @returns {import('./public.js').Readable<T>}
 */ /**
 * Derived value store by synchronizing one or more readable stores and
 * applying an aggregation function over its input values.
 *
 * https://svelte.dev/docs/svelte-store#derived
 * @template {import('./private.js').Stores} S
 * @template T
 * @overload
 * @param {S} stores - input stores
 * @param {(values: import('./private.js').StoresValues<S>) => T} fn - function callback that aggregates the values
 * @param {T} [initial_value] - initial value
 * @returns {import('./public.js').Readable<T>}
 */ /**
 * @template {import('./private.js').Stores} S
 * @template T
 * @param {S} stores
 * @param {Function} fn
 * @param {T} [initial_value]
 * @returns {import('./public.js').Readable<T>}
 */ parcelHelpers.export(exports, "derived", ()=>derived);
/**
 * Takes a store and returns a new one derived from the old one that is readable.
 *
 * https://svelte.dev/docs/svelte-store#readonly
 * @template T
 * @param {import('./public.js').Readable<T>} store  - store to make readonly
 * @returns {import('./public.js').Readable<T>}
 */ parcelHelpers.export(exports, "readonly", ()=>readonly);
parcelHelpers.export(exports, "get", ()=>(0, _indexJs.get_store_value));
var _indexJs = require("../internal/index.js");
const subscriber_queue = [];
function readable(value, start) {
    return {
        subscribe: writable(value, start).subscribe
    };
}
function writable(value, start = (0, _indexJs.noop)) {
    /** @type {import('./public.js').Unsubscriber} */ let stop;
    /** @type {Set<import('./private.js').SubscribeInvalidateTuple<T>>} */ const subscribers = new Set();
    /** @param {T} new_value
	 * @returns {void}
	 */ function set(new_value) {
        if ((0, _indexJs.safe_not_equal)(value, new_value)) {
            value = new_value;
            if (stop) {
                // store is ready
                const run_queue = !subscriber_queue.length;
                for (const subscriber of subscribers){
                    subscriber[1]();
                    subscriber_queue.push(subscriber, value);
                }
                if (run_queue) {
                    for(let i = 0; i < subscriber_queue.length; i += 2)subscriber_queue[i][0](subscriber_queue[i + 1]);
                    subscriber_queue.length = 0;
                }
            }
        }
    }
    /**
	 * @param {import('./public.js').Updater<T>} fn
	 * @returns {void}
	 */ function update(fn) {
        set(fn(value));
    }
    /**
	 * @param {import('./public.js').Subscriber<T>} run
	 * @param {import('./private.js').Invalidator<T>} [invalidate]
	 * @returns {import('./public.js').Unsubscriber}
	 */ function subscribe(run, invalidate = (0, _indexJs.noop)) {
        /** @type {import('./private.js').SubscribeInvalidateTuple<T>} */ const subscriber = [
            run,
            invalidate
        ];
        subscribers.add(subscriber);
        if (subscribers.size === 1) stop = start(set, update) || (0, _indexJs.noop);
        run(value);
        return ()=>{
            subscribers.delete(subscriber);
            if (subscribers.size === 0 && stop) {
                stop();
                stop = null;
            }
        };
    }
    return {
        set,
        update,
        subscribe
    };
}
function derived(stores, fn, initial_value) {
    const single = !Array.isArray(stores);
    /** @type {Array<import('./public.js').Readable<any>>} */ const stores_array = single ? [
        stores
    ] : stores;
    if (!stores_array.every(Boolean)) throw new Error('derived() expects stores as input, got a falsy value');
    const auto = fn.length < 2;
    return readable(initial_value, (set, update)=>{
        let started = false;
        const values = [];
        let pending = 0;
        let cleanup = (0, _indexJs.noop);
        const sync = ()=>{
            if (pending) return;
            cleanup();
            const result = fn(single ? values[0] : values, set, update);
            if (auto) set(result);
            else cleanup = (0, _indexJs.is_function)(result) ? result : (0, _indexJs.noop);
        };
        const unsubscribers = stores_array.map((store, i)=>(0, _indexJs.subscribe)(store, (value)=>{
                values[i] = value;
                pending &= ~(1 << i);
                if (started) sync();
            }, ()=>{
                pending |= 1 << i;
            }));
        started = true;
        sync();
        return function stop() {
            (0, _indexJs.run_all)(unsubscribers);
            cleanup();
            // We need to set this to false because callbacks can still happen despite having unsubscribed:
            // Callbacks might already be placed in the queue which doesn't know it should no longer
            // invoke this derived store.
            started = false;
        };
    });
}
function readonly(store) {
    return {
        subscribe: store.subscribe.bind(store)
    };
}

},{"../internal/index.js":"du7uI","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"dusZ3":[function(require,module,exports,__globalThis) {
var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "fetchE", ()=>fetchE);
parcelHelpers.export(exports, "fetchJson", ()=>fetchJson);
parcelHelpers.export(exports, "retry_after", ()=>retry_after);
parcelHelpers.export(exports, "upgrade_eta", ()=>upgrade_eta);
parcelHelpers.export(exports, "disposition_for", ()=>disposition_for);
parcelHelpers.export(exports, "post_progress", ()=>post_progress);
var _bridgeTs = require("../stores/bridge.ts");
var _chromeJs = require("../stores/chrome.js");
/**
 * What counts as "an action left the island" (docs/ui/chrome.md, the tick
 * contract): a save, a delete, an upload. The method is the honest test — it
 * is what the *server* uses to decide the same question — and it means a write
 * added to any island a year from now reports without anyone remembering to
 * wire it up.
 *
 * Reads are silent, which is the whole point: "everything is saved" is the
 * default fact of your life here and deserves zero pixels. A read expressed
 * as a POST because it carries a body — chunk's search is the one — passes
 * `quiet: true` and says so at the call site.
 */ const A_WRITE = /^(POST|PUT|PATCH|DELETE)$/i;
/**
 * The shell's transport when one is hosting us, the browser's `fetch`
 * otherwise. Feature-detected once: with no bridge this *is* `fetch`, so the
 * guest door's behaviour is unchanged down to the call it makes.
 */ const transport = (0, _bridgeTs.fetch) ?? ((input, init)=>fetch(input, init));
/**
 * A door that answered "no", keeping what the wire said. The rejection is
 * still the sentence every caller already renders — `"<status> <body>"` —
 * and `String(e)`, interpolation and `.replace` read a `String` object
 * exactly as they read a plain string. It now carries the answer's
 * `status` and `headers` too: a `429` names its own wait in `retry-after` /
 * `x-ratelimit-after`, and nothing else on this side knows it (the pacing
 * in `web/apps/kurji/lanli.js` is the reader). A `String`, not an `Error`,
 * because the shape *is* the message.
 */ const refused = (sentence, v)=>Object.assign(new String(sentence), {
        status: v.status,
        headers: v.headers
    });
const fetchE = (input, _init = {})=>{
    const { query, quiet, ...init } = _init;
    const _query = typeof query === 'object' ? Object.entries(query)// Remove all strings that are empty
    .filter(([k, v])=>typeof v === 'boolean' || v)// Map to querystring
    .map(([key, value])=>encodeURIComponent(key) + '=' + encodeURIComponent(value)).join('&') : "";
    const answer = transport(input + (_query ? "?" + _query : ""), init)// A transport-level failure (offline, DNS, a bridge that threw) rejects
    // with an exception object, not a Response. Callers render our rejection
    // as text, so it becomes the same shape an HTTP error does: a sentence.
    .catch((e)=>Promise.reject(`Couldn't reach ${input}: ${e?.message ?? e}`)).then((v)=>Promise.all([
            Promise.resolve(v),
            v.ok ? Promise.resolve("") : v.text()
        ])).then(([v, body])=>v.ok ? Promise.resolve(v) : Promise.reject(refused(`${v.status} ${body ? body : v.statusText}`, v)));
    // Reported here rather than at each island's call sites: this is the one
    // door every write in the system already goes through, and a contract kept
    // in one place is a contract that can't be half-kept.
    return !quiet && A_WRITE.test(init.method ?? "GET") ? (0, _chromeJs.report)(answer) : answer;
};
const fetchJson = (input, init = {})=>fetchE(input, {
        method: "POST",
        ...init,
        body: typeof init.body !== "string" ? JSON.stringify(init.body) : init.body,
        headers: {
            "content-type": "application/json",
            ...init.headers
        }
    });
const retry_after = (url)=>fetch(url, {
        method: "HEAD"
    }).then((r)=>r.status === 202 ? Math.min(Math.max(Number(r.headers.get("retry-after")) || 5, 1), 60) : undefined).catch(()=>undefined);
const upgrade_eta = (url)=>fetch(url, {
        method: "HEAD"
    }).then((r)=>r.ok && r.headers.has("x-upgrade-eta") ? Math.min(Math.max(Number(r.headers.get("x-upgrade-eta")) || 5, 1), 60) : undefined).catch(()=>undefined);
const disposition_for = (body)=>body?.name ? {
        "Content-Disposition": "attachment; filename*=UTF-8''" + encodeURIComponent(body.name).replace(/'/g, "%27")
    } : {};
const post_progress = (input, body, on_progress, extra = {})=>// An upload is an action leaving the island like any other — it just takes
    // its own door, because `fetch` cannot report progress.
    (0, _chromeJs.report)(post_raw(input, body, on_progress, extra));
const post_raw = (input, body, on_progress, extra = {})=>{
    const headers = {
        ...disposition_for(body),
        ...extra
    };
    if (0, _bridgeTs.fetch) return post_bridge(input, body, on_progress, headers);
    return new Promise((resolve, reject)=>{
        const xhr = new XMLHttpRequest();
        xhr.open("POST", input);
        for (const [k, v] of Object.entries(headers))xhr.setRequestHeader(k, v);
        if (on_progress) xhr.upload.onprogress = (e)=>{
            if (e.lengthComputable) on_progress(e.loaded, e.total);
        };
        xhr.onload = ()=>{
            if (xhr.status >= 200 && xhr.status < 300) try {
                resolve(JSON.parse(xhr.responseText));
            } catch  {
                resolve(xhr.responseText);
            }
            else reject(`${xhr.status} ${xhr.responseText || xhr.statusText}`);
        };
        xhr.onerror = ()=>reject("Network error");
        xhr.send(body);
    });
};
const post_bridge = async (input, body, on_progress, headers = {})=>{
    const reply = await (0, _bridgeTs.fetch)(input, {
        method: "POST",
        body,
        headers
    });
    const text = await reply.text();
    if (!reply.ok) throw `${reply.status} ${text || reply.statusText}`;
    const total = body?.size ?? body?.byteLength;
    if (on_progress && total) on_progress(total, total);
    try {
        return JSON.parse(text);
    } catch  {
        return text;
    }
};

},{"../stores/bridge.ts":"1UxLg","../stores/chrome.js":"ke33m","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"1UxLg":[function(require,module,exports,__globalThis) {
/**
 * The Talebox app bridge.
 *
 * The Tauri shell injects `window.__talebox__` before the SPA boots; a plain
 * browser has none. Everything here answers honestly in both worlds: with no
 * bridge nothing is ever pending, because the guest door queues nothing.
 *
 * Dependency-free on purpose (apps that also build for the browser import it),
 * and it never wires itself into `SocketDB`/`fetchE` — it only exposes the
 * seams so the shell can.
 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "pending_default", ()=>pending_default);
parcelHelpers.export(exports, "in_app", ()=>in_app);
parcelHelpers.export(exports, "normalize_pending", ()=>normalize_pending);
parcelHelpers.export(exports, "make_pending_store", ()=>make_pending_store);
parcelHelpers.export(exports, "pending$", ()=>pending$);
parcelHelpers.export(exports, "make_resume_listener", ()=>make_resume_listener);
parcelHelpers.export(exports, "on_resume", ()=>on_resume);
parcelHelpers.export(exports, "is_pending", ()=>is_pending);
parcelHelpers.export(exports, "pending_for", ()=>pending_for);
parcelHelpers.export(exports, "make_socket", ()=>make_socket);
parcelHelpers.export(exports, "fetch", ()=>bridge_fetch);
parcelHelpers.export(exports, "app_info", ()=>app_info);
parcelHelpers.export(exports, "family_info", ()=>family_info);
parcelHelpers.export(exports, "families", ()=>families);
parcelHelpers.export(exports, "switch_family", ()=>switch_family);
var _store = require("svelte/store");
const KINDS = [
    "ok",
    "offline",
    "syncing",
    "signed_out"
];
const pending_default = ()=>({
        count: 0,
        resources: [],
        state: "ok"
    });
// `globalThis` so this also evaluates outside a browser (tests, node)
const bridge = globalThis?.["__talebox__"];
const in_app = !!bridge;
const normalize_pending = (v)=>{
    const resources = Array.isArray(v?.resources) ? v.resources.filter((r)=>typeof r === "string") : [];
    const count = Number.isFinite(v?.count) ? Math.max(0, Math.trunc(v.count)) : resources.length;
    const state = KINDS.includes(v?.state) ? v.state : "ok";
    const r = {
        count,
        resources,
        state
    };
    if (Number.isFinite(v?.synced_at)) r.synced_at = v.synced_at;
    return r;
};
const make_pending_store = (b)=>(0, _store.readable)(pending_default(), (set)=>{
        // No bridge -> a constant store; there is nobody to hear from
        if (!b) return;
        let alive = true;
        // One-shot first, so the widget doesn't wait for the first change
        Promise.resolve(b.pending?.()).then((v)=>{
            if (alive && v) set(normalize_pending(v));
        }, ()=>{} // a bridge that can't answer stays at the default
        );
        const off = b.on_pending?.((v)=>set(normalize_pending(v)));
        return ()=>{
            alive = false;
            if (typeof off === "function") off();
        };
    });
const pending$ = make_pending_store(bridge);
const make_resume_listener = (b)=>(cb)=>b?.on_resume ? b.on_resume(cb) : ()=>{};
const on_resume = make_resume_listener(bridge);
const is_pending = (state, resource)=>!!resource && !!state?.resources?.some((r)=>r === resource || r.startsWith(resource + "/"));
const pending_for = (resource)=>(0, _store.derived)(pending$, (p)=>is_pending(p, resource));
const make_socket = bridge?.make_socket?.bind(bridge);
const bridge_fetch = bridge?.fetch?.bind(bridge);
const app_info = ()=>bridge?.app_info ? bridge.app_info().catch(()=>undefined) : Promise.resolve(undefined);
const family_info = ()=>bridge?.family ? bridge.family().catch(()=>undefined) : Promise.resolve(undefined);
const families = ()=>bridge?.families ? bridge.families().catch(()=>[]) : Promise.resolve([]);
const switch_family = (root)=>bridge?.switch_family ? bridge.switch_family(root) : Promise.resolve(undefined);

},{"svelte/store":"d3YTh","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}],"ke33m":[function(require,module,exports,__globalThis) {
/**
 * The one channel from an island to the chrome.
 *
 * An island is its own Svelte root, so it cannot slot a component into the
 * chrome's tree (docs/ui/plan.md, "The shape"). But some of what the chrome
 * shows is a fact only the island holds — chunk knows how many chunks you can
 * see, kurji knows your quota — and those belong in the identity popover, not
 * in a third copy of a user card per app.
 *
 * So: one store, written by the island, read by the chrome. Nothing else goes
 * through here. If the chrome starts wanting a second kind of fact, it wants a
 * second field on this payload, not a second mechanism.
 *
 * Publishing is part of the destroy contract: an island that sets this must
 * clear it on destroy, or the chrome will report the last island's numbers as
 * if they were this one's.
 *
 *     $: identity$.set({ lines: [["Owned", n]] })
 *     onDestroy(() => identity$.set(null))
 */ var parcelHelpers = require("@parcel/transformer-js/src/esmodule-helpers.js");
parcelHelpers.defineInteropFlag(exports);
parcelHelpers.export(exports, "identity$", ()=>identity$);
parcelHelpers.export(exports, "work$", ()=>work$);
parcelHelpers.export(exports, "takeovers$", ()=>takeovers$);
parcelHelpers.export(exports, "berth$", ()=>berth$);
parcelHelpers.export(exports, "fired", ()=>fired);
parcelHelpers.export(exports, "landed", ()=>landed);
parcelHelpers.export(exports, "failed", ()=>failed);
parcelHelpers.export(exports, "resolved", ()=>resolved);
parcelHelpers.export(exports, "remote", ()=>remote);
/**
 * The four events as one call, because almost every action an island takes is
 * a promise and the bookkeeping is the same every time.
 *
 * The part worth stating out loud is what a success does to an *older*
 * failure. A jam is outstanding until something clears it, and nothing else
 * can: the write that failed is gone, and no island is going to retry it on
 * your behalf. What proves the trouble is over is **the next write that
 * lands** — so one does, and the backlog it was holding goes with it, ticking
 * as it clears. That is the catch-up whirr, and it is why `resolved()` says
 * the save it was carrying "counts, late".
 *
 * A save is not required to be the *same* save. You edit, you go through a
 * tunnel, the save fails and the gear parks; you come back, save anything at
 * all, and the machine re-engages. Insisting on the original write would
 * leave the gear squatting on the corner over a draft the person has since
 * moved on from.
 *
 * Rejections pass straight through — every caller's `catch` still runs, and
 * nothing here changes what an island does about its own errors.
 */ parcelHelpers.export(exports, "report", ()=>report);
var _store = require("svelte/store");
const identity$ = (0, _store.writable)(null);
const work$ = (0, _store.writable)({
    inflight: 0,
    ticks: 0,
    remotes: 0,
    jams: 0
});
const takeovers$ = (0, _store.writable)([]);
const berth$ = (0, _store.derived)(takeovers$, (l)=>l.length ? l[l.length - 1] : null);
const bump = (d)=>work$.update((w)=>({
            ...w,
            ...d(w)
        }));
const fired = ()=>bump((w)=>({
            inflight: w.inflight + 1
        }));
const landed = (n = 1)=>bump((w)=>({
            inflight: Math.max(0, w.inflight - 1),
            ticks: w.ticks + n
        }));
const failed = ()=>bump((w)=>({
            inflight: Math.max(0, w.inflight - 1),
            jams: w.jams + 1
        }));
const resolved = ()=>bump((w)=>({
            jams: Math.max(0, w.jams - 1),
            ticks: w.ticks + 1
        }));
const remote = (n = 1)=>bump((w)=>({
            remotes: w.remotes + n
        }));
function report(promise) {
    fired();
    return promise.then((v)=>{
        landed();
        for(let n = (0, _store.get)(work$).jams; n > 0; n--)resolved();
        return v;
    }, (e)=>{
        failed();
        throw e;
    });
}

},{"svelte/store":"d3YTh","@parcel/transformer-js/src/esmodule-helpers.js":"fVvIk"}]},["hQP4I"], null, "parcelRequire0086", {})

//# sourceMappingURL=inline.2e04064d.js.map
