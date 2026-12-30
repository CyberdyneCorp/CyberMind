# Working together

Several people can edit one map at the same time. This needs a server that merges what they do, and an account there.

> **There is no public server yet**, and no sign-in inside the app. The published app says nothing about sharing. This page is for
> whoever [runs the server](https://github.com/CyberdyneCorp/CyberMind/blob/main/crates/cybermind-server/README.md) to try
> it. Everything else in CyberMind works without it, and will go on doing so.

<figure class="picture">
<video controls muted playsinline preload="none" width="2112" height="796" poster="../shared/pictures/app/co-editing.webp" aria-label="Two people edit one map"><source src="../shared/pictures/app/co-editing.mp4" type="video/mp4"></video>
<figcaption>32 seconds, without sound. Ann shares a map and invites Ben. Both add topics at the same time. Ben loses the connection
and goes on typing, and Ann gets the new topic when it is back. Ann's undo then takes back only Ann's own topic. Waiting times are
shortened.</figcaption>
</figure>

## Share a map

1. Click **Share** next to **Export**, and then **Share this map**. The map, its pictures and its attached files go to the
   server that is named there. Whoever runs that server can read them.
2. Type a mail address, choose what the person may do, and click **Invite**.
3. Copy the link and send it yourself. CyberMind sends no mail. The link works once, for seven days, and only for an account
   with that address.

| Role | May |
|---|---|
| Can view | See the map and what the others do |
| Can comment | The same. Comments are not in the app yet |
| Can edit | Change the map |
| Owner | All of it, and decide who has access. There is always exactly one |

The same dialog changes roles, withdraws access, hands the map to another owner, and gives access to everyone in your organization.

## Open a map of someone else

Open the link in the browser, or paste it under **Open Shared Map…** in the File menu. Nothing happens before you click
**Open**. Your own map comes back when you choose **Close Shared Map**.

## What is different in a shared map

- Circles next to **Share** show who is there. Coloured frames with names show what they have selected.
- If two people change different things, both changes stay. If they change the same title at the same moment, everyone sees the
  same one of the two. Notes merge letter by letter.
- [Undo](saving.md) takes back only what you did.
- What the [assistant](assistant.md) suggests is only on your screen until you keep it.
- Changes are stored on the server at once. **Save** writes a copy to a file.
- Collapsed branches are part of the map, so they are collapsed for everyone, and viewers cannot collapse any.

## Without a connection

Go on as usual. The button says **Offline, changes are kept here**, and the changes are sent when the connection is back, also after
a restart. If you have lost access meanwhile, they reach nobody, and you can keep the map as a copy.

## Stop sharing

**Stop sharing…** in the dialog ends the access of everyone else and deletes the map from the server, with its history. It takes some
seconds, because the last changes of the others may still be on their way. The map stays with you as your own.

## Connect the app to a server

The desktop app reads these variables when it starts:

| Name | Meaning |
|---|---|
| `CYBERMIND_SERVER` | Address of the server. It must begin with `https`, except on this computer |
| `CYBERMIND_WEB_APP` | Address of the web app, for links that others can open |
| `CYBERMIND_TOKEN` | An access token of the identity service for this server |
| `CYBERMIND_ORGANIZATION` | The id of your organization, if you want to share with it |

The first two can also be set while building. In the web app, the address is in the page, as
`<meta name="cybermind-server" content="https://…">`. The page that signs people in puts the token into `sessionStorage` as
`cybermind.token`, and the organization as `cybermind.organization`. When a token ends, the app keeps your changes and says that you
are signed out.
