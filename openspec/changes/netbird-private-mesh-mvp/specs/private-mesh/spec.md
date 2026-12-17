# Private Mesh Specification

## Purpose

Define CHITA's MVP private connectivity using NetBird as its network overlay and relay provider. CHITA application identity and authorization remain independent of network membership.

## Requirements

### Requirement: NetBird provides private peer connectivity

The deployment MUST use an organization-controlled NetBird control plane and authorized NetBird peers. CHITA peer transport MUST use addresses reachable on that private overlay; the network MUST permit direct connectivity or NetBird's built-in relay fallback.

#### Scenario: Authorized peers connect over the overlay

- GIVEN two devices enrolled in the same organization-controlled NetBird network
- WHEN the devices establish CHITA peer connectivity
- THEN the transport uses their private overlay addresses
- AND connectivity works directly or through NetBird Relay

#### Scenario: Device is not enrolled

- GIVEN a device that is not authorized by the NetBird control plane
- WHEN it attempts to reach a CHITA peer over the private overlay
- THEN NetBird access policy denies the connection

### Requirement: CHITA does not operate a relay service

The MVP MUST NOT require CHITA-owned public relay, signaling, STUN, or generic TCP forwarding services. NetBird's existing network services MUST provide any required relay behavior.

#### Scenario: Direct peer connectivity is unavailable

- GIVEN two authorized peers that cannot establish a direct path
- WHEN NetBird selects its relay fallback
- THEN traffic is relayed by NetBird
- AND no CHITA relay process is required

#### Scenario: CHITA relay deployment is absent

- GIVEN the MVP deployment contains no `nat-relay-server`
- WHEN authorized peers connect through NetBird
- THEN the private-mesh workflow remains available

### Requirement: CHITA peers avoid public discovery

CHITA peer configuration MUST use explicitly authorized private overlay addresses and MUST NOT depend on public bootstrap peers or public CHITA Circuit Relay for the MVP.

The configured listen and bootstrap values MUST be numeric private IP multiaddresses using TCP or UDP with QUIC v1. Public IPs, DNS addresses, and `/p2p-circuit` addresses MUST be rejected.

#### Scenario: Peer starts with private bootstrap configuration

- GIVEN a CHITA peer has authorized NetBird overlay bootstrap addresses
- WHEN it starts peer discovery
- THEN it attempts only the configured private peers
- AND it does not contact public bootstrap services
- AND the CLI reports transport connectivity without implying repository access

#### Scenario: No private bootstrap peers are configured

- GIVEN a CHITA peer has no authorized private bootstrap addresses
- WHEN it starts
- THEN it reports that peer connectivity is unavailable
- AND it does not open a listener
- AND it does not silently fall back to public discovery

#### Scenario: CLI connects only configured private peers

- GIVEN a repository has a valid private listen address and explicit private bootstrap peers
- WHEN the operator runs `chita network connect`
- THEN the CLI listens on the configured address and dials only those peers
- AND it reports successful peer pings
- AND it exchanges no repository data

### Requirement: Network membership does not replace CHITA identity

CHITA MUST independently authenticate and authorize application peers; NetBird membership alone MUST NOT grant repository or organization-level access.

#### Scenario: Enrolled but unauthorized CHITA identity

- GIVEN a device is enrolled in NetBird but its CHITA identity is not trusted
- WHEN it requests CHITA application data
- THEN CHITA rejects the request

