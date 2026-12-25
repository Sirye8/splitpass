# Get a server file

Some games refuse your country even when the block itself is gone. Roblox, for example, shows error 524. SplitPass can send your picked apps through a server somewhere else, and for that it needs a small WireGuard file ending in `.conf`. You get one from a VPN service, or from a server of your own.

You don't need any of this if Discord, Roblox or your game already works in full mode.

## Which one to pick

| Service | Free? | What you get |
| --- | --- | --- |
| **[Proton VPN](#proton-vpn-free)** | Yes | Servers in ten countries and no data limit, on one device at a time. Free servers can get busy. |
| [Mullvad](https://mullvad.net/en/account/wireguard-config) | No, €5 a month | Any country they have. You don't need an email address to sign up. |
| [Windscribe](https://windscribe.com/myaccount/config-generator) | Not the files | The free plan only works in their own app. The cheapest paid plan is $3 a month. |
| [IVPN](https://www.ivpn.net/account/wireguard-config), [AirVPN](https://airvpn.org/generator/), [Surfshark](https://my.surfshark.com), [NordVPN](https://my.nordaccount.com) | No | All of them let paying customers download WireGuard files. Handy if you already have one. |
| [A server of your own](#a-server-of-your-own) | Depends | No one else on it, but you set it up yourself. |

Start with Proton VPN. It's the only free service we found that gives out these files. If it's too slow in the evening, a paid one is usually steadier. The free plans of PrivadoVPN and Windscribe don't include files.

Prices and plans were checked in December 2026. SplitPass has no deal with any of these services.

## Proton VPN (free)

1. Make a free account at [account.protonvpn.com](https://account.protonvpn.com). Use your own, because a free account allows one connection at a time and a shared one keeps cutting people off.
2. Open **Downloads**, then scroll to **WireGuard configuration**.
3. Type any name and pick **Windows**. Leave the other options as they are.
4. Choose a free server near you, but in a country where your game works. Closer means a lower ping.
5. Press **Create**, then **Download**.
6. [Import the file](#import-it).

The free countries are the Netherlands, Japan, Romania, Poland, Norway, Switzerland, Singapore, Mexico, Canada and the United States.

**Proton's site won't open?** Your provider may block it. In SplitPass, add `protonvpn.com` and `proton.me` as websites on the **Apps** tab, connect in full mode and try again.

## Other VPN services

The steps are nearly the same everywhere:

1. Sign in on the service's website, not in its app.
2. Look for **WireGuard configuration**, **Config generator** or **Manual setup**.
3. If it asks for a key, let it generate a new one.
4. Pick Windows, then one server in the country you want. Don't pick "all" or multi-hop.
5. Download the `.conf` file. If you get a `.zip`, unzip it and use one file from it.

| Service | Where to find it |
| --- | --- |
| Mullvad | Log in, then **WireGuard configuration** |
| Windscribe | **My Account**, **Config Generator**, **WireGuard**. Use port 443 if you aren't sure. |
| IVPN | Account page, **WireGuard config file generator** |
| AirVPN | **Client Area**, **Config Generator**, then WireGuard |
| Surfshark | **VPN**, **Manual setup**, **Desktop or mobile**, **WireGuard**. Generate the key pair before you download the file, or the key will be missing from it. |
| NordVPN | Nord Account, **NordVPN**, **Set up NordVPN manually**, then choose a server and WireGuard |

These menus change now and then. We've only used SplitPass with Proton's files so far, so [tell us](https://github.com/Sirye8/splitpass/issues) if one of the others doesn't work.

## A server of your own

Any WireGuard server works, such as a rented virtual server or a router at a friend's place abroad. [wg-easy](https://github.com/wg-easy/wg-easy) is a simple way to run one: it has a web page where you add a client and download its `.conf` file. The country your apps come out in is the one the server is in.

## Import it

1. In SplitPass, open **Settings** and press **Import a server file**. Pick the file.
2. Go to **Home** and connect in full mode.
3. Press **Check connection**. It shows which country your picked apps come out in.
4. Delete the downloaded file. It holds your private key as plain text, and SplitPass keeps its own encrypted copy.

Never post the file or send it to anyone. Whoever has it can use your connection.

## If it doesn't work

### "It needs an IPv4 address"

SplitPass needs the server's address as numbers, and some services write a name instead. You can swap it yourself:

1. Open the file in Notepad and find the line that starts with `Endpoint`, for example `Endpoint = us-nyc.prod.surfshark.com:51820`.
2. Look the name up in PowerShell:

   ```powershell
   Resolve-DnsName us-nyc.prod.surfshark.com -Type A
   ```

3. Replace the name with one of the addresses it shows, and keep the `:` and the number after it, like `Endpoint = 146.70.186.117:51820`.
4. Save the file and import it again.

Services change these addresses sometimes. If the server stops answering later, look it up again or download a new file.

### Other problems

| What you see | What to do |
| --- | --- |
| That file lists several servers | Download a file for a single server. |
| A key in that file is damaged | Download it again. If the key is missing, let the service generate a new one first. |
| Your own server didn't answer | Wait a few minutes, since a new key takes a moment to work. Then try another server. Check that the file hasn't expired and that no other device uses it. |
| It connects, but the ping is high | Pick a server closer to you. |
| The game still refuses you | Check connection shows the country you come out in. Pick a server in a country where the game is available, then restart the game. |
