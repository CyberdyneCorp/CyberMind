# The assistant

The assistant can expand, summarise and reorganise a map, or make one from a PDF or a web page. It uses Claude, a language
model by Anthropic. It is optional, and everything else works without it.

{{#include generated/figure-assistant.md}}

## Set it up

1. Press <kbd>Cmd/Ctrl</kbd>+<kbd>J</kbd>.
2. Click **Get a key**. This opens the [Claude Platform](https://platform.claude.com/settings/keys), where you make an API
   key. You need an account there with billing.
3. Paste the key and click **Use this key**.

Anthropic charges your account for what you use. Set a spending limit for the key. CyberMind gets nothing of it and does not
see your account.

On the desktop, the key is kept in the keychain of the system. In a browser it is forgotten when you close the tab, so you
have to enter it again. The key is never a part of a map.

## Ask

Write what you want, such as "Turn the notes of this branch into to-dos". The buttons **Expand**, **Summarise** and
**Reorganise** work on the selected topic. **What is missing?** only answers and changes nothing.

- **PDF**: add a file of up to 22 MB, and it becomes a map below the selected topic.
- **Web page**: write its address into the question. The assistant reads only pages whose address you write yourself, and
  at most five for each question. It cannot read pages that need a login or JavaScript.
- **Diagrams**: it can change them and draw new ones.

One question can lead to at most 40 steps. **Stop** ends it earlier.

## Keep or discard

Everything the assistant changes is marked in green, and a bar offers **Keep** and **Discard**. If you go on editing or
save, the changes are kept. One undo takes back all of them.

The assistant makes mistakes, like all language models. Read what it writes.

## Privacy

- Nothing is sent before you ask something.
- Then your question, the PDF you add and the parts of the map that the assistant reads go to Anthropic. Anthropic keeps
  them for 30 days.
- They go there directly from your computer. CyberMind has no server in between.

## Models

Choose the model under **Model and key**.

{{#include generated/models.md}}

If a model declines a request, another Claude model may answer it. This does not happen with Haiku.
