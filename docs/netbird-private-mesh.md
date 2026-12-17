# NetBird Private Mesh MVP

## Status and boundary

This is the network foundation for CHITA's MVP, not a CHITA relay implementation. Use an organization-controlled NetBird self-hosted deployment for Management, Signal, Relay, STUN, and peer enrollment. NetBird Relay is the fallback when peers cannot establish a direct path. Do not deploy or expose `nat-relay-server`.

NetBird provides encrypted network reachability. It does not replace CHITA peer identity, repository authorization, or protocol security. NetBird ACLs also do not block a device's general Internet egress; OS/infrastructure firewall enforcement is a separate, deferred capability.

## Self-hosted control plane

1. Select an organization-owned DNS name, TLS certificates, and a private address range that does not overlap existing networks. Treat `10.240.0.0/16` in the architecture proposal as an example, not a default.
2. Deploy the current [NetBird self-hosted Quickstart](https://docs.netbird.io/selfhosted/selfhosted-quickstart), which uses NetBird's combined server setup. Use the [advanced guide](https://docs.netbird.io/selfhosted/selfhosted-guide) only when an external identity provider or other advanced requirements demand it; do not copy its legacy multi-container deployment for a new MVP. Expose only the endpoints required by enrolled clients and restrict administrative Dashboard access to trusted administrators.
3. Store the generated client credentials and server secrets in the organization's secret manager. Do not commit them to this repository.
4. Create one CHITA MVP network and groups for developers and compute peers. Begin with default-deny peer policies and add only required source, destination, and protocol rules.
5. Record the deployment's DNS names, assigned peer addresses, and approved application ports in the operator's secure inventory. Do not hardcode a CIDR or public endpoint into CHITA source.

## Enroll and authorize peers

Enroll two test devices through the organization's NetBird control plane. Confirm both appear as authorized peers and receive addresses from the selected overlay range. Apply the smallest policy that allows the test devices to reach each other on the future CHITA transport port; do not enable broad subnet routing or unrestricted peer-to-peer access for convenience.

Keep the Dashboard administrative. Any public endpoint needed by remote clients belongs to the NetBird control plane, not to a CHITA-owned relay service.

## CHITA peer configuration contract

Configure `network.listen_addr` with this device's private NetBird address and `network.bootstrap_peers` with explicitly authorized peer addresses in `.chita/config.toml`. Use numeric IP multiaddresses; public addresses, DNS names, and CHITA Circuit Relay addresses are rejected. The supported transports are TCP or UDP with QUIC v1.

```toml
[network]
listen_addr = "/ip4/100.100.0.10/udp/4001/quic-v1"
bootstrap_peers = ["/ip4/100.100.0.11/udp/4001/quic-v1"]
```

Replace the example addresses and port with the values assigned and permitted by the NetBird deployment. An empty bootstrap list means peer networking is unavailable; CHITA does not discover or contact public bootstrap services.

Select a CHITA identity, then start the transport check:

```powershell
chita identity use <identity-name>
chita network connect
```

The command listens on the configured private address, dials only configured bootstrap peers, and reports connections and ping responses. It uses the selected CHITA Ed25519 key as the libp2p transport identity. Set `CHITA_KEYSTORE_PASS` or enter the identity passphrase when prompted. Press Ctrl+C to stop.

This command verifies transport reachability only. It does not exchange repository data or implement application-level peer authorization; NetBird membership and a successful ping do not grant CHITA access. Application requests must still authenticate and authorize the CHITA identity independently.

## Smoke test

1. On both enrolled devices, verify the peer is connected in the NetBird client and control-plane view.
2. Verify the selected ACL permits only the intended test flow. Use an approved network diagnostic between the two private overlay addresses; allow ICMP only temporarily if the diagnostic requires it.
3. Confirm the connection path is direct when possible. To validate fallback, use an approved test topology where direct connectivity is unavailable and verify NetBird reports/uses its Relay path. Do not infer relay use just from successful ping.
4. Run `chita network connect` on both devices and verify the configured peer connects and responds to pings. To validate fallback, use an approved topology where direct connectivity is unavailable and verify NetBird reports/uses its Relay path.
5. Application-level identity rejection is not yet testable: the MVP transport command has no repository data protocol. Verify this scenario when that protocol and authorization layer are implemented.

## MVP limitations

- The self-hosted NetBird stack is deployed and operated separately; this repository does not vendor or maintain its compose files.
- The standalone `nat-relay-server/` prototype is not a workspace member, dependency, or MVP deployment component.
- King, Worker, CAS, external egress allowlists, OS-level Internet blocking, multi-organization isolation, high availability, and centralized observability are deferred.
- `chita network connect` is a transport/ping check, not repository synchronization or proof of application authorization.
