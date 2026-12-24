import { connect, createServer, type Server } from "node:net";

/** Listens on a loopback port of the host and passes each connection to another address (the guest's SSH). */
export function forwardPort(localPort: number, target: { host: string; port: number }): Promise<Server> {
  const server = createServer((inbound) => {
    const outbound = connect(target.port, target.host);
    inbound.pipe(outbound).pipe(inbound);
    const end = () => {
      inbound.destroy();
      outbound.destroy();
    };
    inbound.on("error", end).on("close", end);
    outbound.on("error", end).on("close", end);
  });
  return new Promise((resolve, reject) => server.once("error", reject).listen(localPort, "127.0.0.1", () => resolve(server)));
}
