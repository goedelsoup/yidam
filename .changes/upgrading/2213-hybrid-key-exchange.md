### Outbound connections offer a post-quantum key exchange

**Every connection yidam opens now offers `X25519MLKEM768` first** (#2213).
It is a hybrid of ML-KEM-768 and X25519, as RFC 10024 defines it.
A recorded session then stays private even against a future quantum computer.
S3, STS and S3 Vectors already accept it.

**A server without it still connects.** It picks X25519, as before.
`api.github.com` is one such server, and the GitHub App path works unchanged.

**The first message of each connection grows by about 1.2 kB.**
A middlebox that mishandles a split `ClientHello` would show as a connection failure.
There is nothing to configure, and nothing to turn off.
