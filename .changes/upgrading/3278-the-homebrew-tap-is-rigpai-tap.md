### The Homebrew tap is `rigpai/tap`

**This affects anyone who installed yidam with Homebrew (#3278).** The install line is now
`brew install rigpai/tap/yidam`. The tap moved with the repository, from `goedelsoup/tap`.

An install from the old tap keeps updating while GitHub redirects the old address.

**What to do.** Move to the new tap when it suits you:

```sh
brew uninstall yidam
brew untap goedelsoup/tap
brew install rigpai/tap/yidam
```
