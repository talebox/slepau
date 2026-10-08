/**
 * Adapted from https://github.com/reach/router/blob/b60e6dd781d5d3a4bdaaf4de665649c0f6a7e78d/src/lib/history.js
 *
 * https://github.com/reach/router/blob/master/LICENSE
 * */

function getLocation() {
  return {
    ...window.location,
    state: window.history.state,
    key: (window.history.state && window.history.state.key) || "initial"
  };
}

function createHistory() {
  const listeners = [];

  return {
    // Read live so raw history.pushState calls elsewhere can't leave us stale.
    get location() {
      return getLocation();
    },

    listen(listener) {
      listeners.push(listener);

      const popstateListener = () => {
        listener({ location: getLocation(), action: "POP" });
      };

      window.addEventListener("popstate", popstateListener);

      return () => {
        window.removeEventListener("popstate", popstateListener);

        const index = listeners.indexOf(listener);
        listeners.splice(index, 1);
      };
    },

    navigate(to, { state, replace = false } = {}) {
      state = { ...state, key: Date.now() + "" };
      // try...catch iOS Safari limits to 100 pushState calls
      try {
        if (replace) {
          window.history.replaceState(state, null, to);
        } else {
          window.history.pushState(state, null, to);
        }
      } catch (e) {
        window.location[replace ? "replace" : "assign"](to);
      }

      const location = getLocation();
      listeners.forEach(listener => listener({ location, action: "PUSH" }));
    }
  };
}

const globalHistory = createHistory();
const { navigate } = globalHistory;

export { globalHistory, navigate };
