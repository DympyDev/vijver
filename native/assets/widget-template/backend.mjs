// {{name}}'s backend: Vijver runs it in the widget's folder while the widget is in the
// sidebar, and talks to it in JSON lines over stdin and stdout:
// https://vijver-shell.app/build/widget-api/#programs-and-backends
//
// In:  {"type":"settings","data":{…}}, {"type":"request","id":1,"method":"…","params":…}
// Out: {"type":"state","data":…}, {"type":"reply","id":1,"result":…} (or "error"),
//      {"type":"log","message":"…"}

import readline from "node:readline";

const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");

let settings = {};
const methods = {
  hello: () => "Hello!",
};

readline
  .createInterface({ input: process.stdin })
  .on("line", (line) => {
    const message = JSON.parse(line);
    if (message.type === "settings") settings = message.data;
    else if (message.type === "request") {
      const method = methods[message.method];
      if (method) send({ type: "reply", id: message.id, result: method(message.params) });
      else send({ type: "reply", id: message.id, error: `no method ${message.method}` });
    }
  })
  // Vijver closed stdin: time to go.
  .on("close", () => process.exit(0));

send({ type: "log", message: `started (Node ${process.version})` });
const tick = () => send({ type: "state", data: { time: new Date().toLocaleTimeString() } });
tick();
setInterval(tick, 5000);
