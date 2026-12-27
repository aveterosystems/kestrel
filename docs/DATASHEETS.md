# Datasheets

Where the datasheet of a part comes from, for the designer and for the [assistant](ASSISTANT.md). Both use the same code (`crates/documents`) and the same shelf, so a document that one of them gets is there for the other.

## In the window

| What | Where |
|---|---|
| Get the one the part names, open it, see where it came from | Properties, Datasheet |
| Add or replace a PDF | Properties, Datasheet, **Add PDF…** or **Replace…**. Or drop it on the window with the part selected |
| Open or add one from the drawing | Right-click the part, **Datasheet**. Also in the Design menu and the command search |
| Find words in it | The box in its window. It names the pages, best first, and opens the best |
| Ask Microchip's documents, which programs can't download | Properties, Datasheet, **Search Microchip’s documents** |
| Search the web | Properties, Datasheet, **Search the web**, in the browser |
| See which parts have none | Bill of materials, grouped, **… without datasheet**. Also Design, **Parts without a datasheet** |

It all works with the assistant switched off. Pressing **Get** is the leave to fetch that one document. The assistant needs the web to be allowed for the project.

Chips always count as needing a datasheet. Diodes, transistors and the like do if they name one. Resistors, capacitors, connectors and test points don't.

## Where they come from

In this order:

1. **The shelf**, a folder on this computer beside the settings. Each document is fetched once.
2. **The address that the part names**, from its symbol, its footprint or the library.
3. **Where the maker moved it to.** KiCad's libraries name many old addresses. The new ones are in `fetch/makers.rs`, for Diodes, onsemi, Sensirion and SiTime. Those of ST and Maxim are there too, but their servers give programs nothing today.
4. **Microchip's own server for AI tools**, for its parts. It gives passages of its documents with their page, not the PDF.
5. **A web search by the assistant**, with the part number and "datasheet pdf". It takes the maker's own copy first, then a distributor's. The document is read, but only kept for the part if its first pages name the part.
6. **The user**, who is asked before any value is chosen.

If none gives it, the assistant takes another part whose datasheet can be read, or says which document is missing. A proposal names the new parts whose datasheet wasn't read.

## What we respect

- **We say what we are.** Every request goes out as `document-reader`. We don't pose as a browser, and don't get past a check for programs. No name, project or address of the user goes along.
- **`robots.txt` is asked first**, on every server and after every redirect, by [RFC 9309](https://www.rfc-editor.org/rfc/rfc9309). What it closes isn't fetched.
- **A server that doesn't answer for its `robots.txt` counts as closed**, by 2.3.1.4 of the same RFC. ST's is such a one, so its PDFs come from a search or from the user.
- **Terms that forbid programs count too.** Farnell's do ([terms](https://www.farnell.com/terms/), 6 (4)), so it's never asked.

| Source | What we read | So |
|---|---|---|
| Microchip | `robots.txt` closes the PDFs. The [terms of its MCP server](https://www.microchip.com/en-us/resources/model-context-protocol-server) allow it "solely to access publicly available Microchip data for lawful purposes, including integration with AI tools and agents" | We ask that server, and never the PDFs |
| Diodes | `robots.txt` closes `/assets/Datasheets/`, which KiCad names, and leaves `/datasheet/download/` open, which its own pages link to. It also says `ai-train=no, use=reference` | We use the open one, to read and refer to |
| LCSC | `robots.txt` leaves it open, and the terms say nothing on programs | Fetched where a part or a search names it |
| Nordic | Its server for AI tools needs an account | Not used |
| DigiKey, Mouser, RS, TME | `robots.txt` was asked. The terms couldn't be read by a program | Only where a search names a copy and `robots.txt` leaves it open |

**What a search finds can be anyone's copy**, such as that of a university or a shop. We ask its `robots.txt`, but nobody has read the terms of each. The address stays with the document, and Properties names the server if it isn't the maker's.

## How well it works

Measured on 27 December 2026 with 75 parts of about 35 makers: 29 that the eight trial briefs use, and 46 more. The list was fixed before. Each address was asked once or twice.

| | 75 parts | 29 of the briefs |
|---|---|---|
| Before, by the address the part names | 30 | 19 |
| Now, by the address or where it went | 32 | 17 |
| Now, with the assistant's search | 59 | 24 |
| And from Microchip's server | 3 | 2 |
| And of the same part from another maker | 5 | 3 |
| Not read | 8 | 0 |

- **Before** includes eight that aren't fetched any more, as `robots.txt` closes them or doesn't answer: MCP73831, three of Diodes and four of ST. Five of the parts weren't asked with the old code.
- **Not read**: STM32F103C8, nRF52840, TMC2209, CP2102N, FT232R, RV-3028-C7, a card socket from Würth and the SG-210SCD. The last gave the sheet of another version.
- **A search differs from day to day.** The figures with it are from one run.
- The rest of the way to 95 % are makers that refuse every program: ST, Silicon Labs, FTDI, Nordic, Micro Crystal, Würth and Analog Devices. There the user adds the PDF.

To measure the addresses again: `cargo run --release -p ecad-documents --example getting -- <list> <folder>`.

## Limits

- Whether a document names its part goes by the first six letters and digits. That can't tell AP3211 from AP3211H, and misses families such as L78 for L7805. So it's a warning, and never refuses.
- Scanned pages have no text to find. They're shown as a picture.
