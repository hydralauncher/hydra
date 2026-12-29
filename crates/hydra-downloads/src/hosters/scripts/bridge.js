// Turns the app's `start(name, argument)`, which returns a number, into the
// promises prelude.js expects. The app calls the function that this returns
// with that number when the work ends.
(host) => {
  const waiting = new Map();
  for (const name of ["sleep", "request", "pageLoad", "pageEval"]) {
    host[name] = (argument) =>
      new Promise((resolve, reject) => {
        waiting.set(host.start(name, String(argument)), { resolve, reject });
      });
  }
  globalThis.__host = host;
  return (id, value, error) => {
    const { resolve, reject } = waiting.get(id);
    waiting.delete(id);
    if (error == null) resolve(value);
    else reject(new Error(error));
  };
};
