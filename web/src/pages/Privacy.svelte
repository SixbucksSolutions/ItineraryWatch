<!-- The privacy policy at `/privacy` (E0.8-T02-S02, D120 10), signed in or out. Markup, and the
     props every page is given. -->
<script lang="ts">
  import type { PageProps } from "../pages.ts";

  // The page shows nothing from its props, but `pages.ts` gives every page the same ones, and a
  // caller MAY give none, as Admin.svelte does.
  const { context: _context }: Partial<PageProps> = $props();
</script>

<h1>Privacy policy</h1>
<p>Effective 2026-12-06.</p>
<p>
  This policy covers the ItineraryWatch instance at itinerarywatch.com. ItineraryWatch is
  open-source software, under the MIT License, that anyone can run for themselves. This instance is
  run by its operator for themselves and their family, and its accounts are by invitation only. An
  instance of ItineraryWatch run by someone else is theirs, and this policy does not cover it.
</p>

<h2>What ItineraryWatch keeps about you</h2>
<ul>
  <li>
    Your email address. ItineraryWatch receives it from Clerk, its sign-in service, each time you
    sign in, and uses it to send your watches' summaries and to show it to you.
  </li>
  <li>Your time zone, if you set one, for showing times to you.</li>
  <li>Your watches: each one's title and its search URLs.</li>
  <li>
    A record of each day's summary for each of your watches: whether it was sent, its subject line,
    which holds the watch's title, and any error from the email service, with addresses hidden.
  </li>
  <li>
    A link from your account at Clerk to your account here: Clerk's id for you, kept in one record
    that nothing else shows.
  </li>
</ul>
<p>
  Each search is read once a day, and what it finds is kept as the search's history: when it was
  read, which sailings it listed, and every version of each sailing's itinerary. Searches and their
  history are shared, not tied to your account: watches with the same search URL share one search,
  and a sailing's history is shared by every search that lists it. A search's URL and its history
  are kept after a watch is removed, since ItineraryWatch never discards a sailing's history.
</p>
<p>
  Other users cannot see your account or your watches. Someone whose own watch has listed a sailing
  can see that sailing's history, which can show that another search still reads it, but never whose
  search it is or its URL.
</p>
<p>
  The operator of this instance can read everything it keeps, and can also see what Clerk keeps
  about you, in Clerk's dashboard. When a search cannot be read, the operator is emailed about it,
  with the search's URL.
</p>

<h2>What ItineraryWatch receives from Google</h2>
<p>
  If you sign in with Google, Google shares your Google account's email address, name and picture
  with Clerk, under the openid, email and profile permissions, and Clerk keeps them, as below.
  ItineraryWatch itself receives only your email address, and uses it only as this policy says. It
  does not sell it, use it for advertising or to train AI models, or share it with anyone but the
  services below. ItineraryWatch's use and transfer of information received from Google follows the
  Google API Services User Data Policy.
</p>

<h2>Who handles it</h2>
<ul>
  <li>
    Clerk runs sign-in and your session. It keeps your email address, your password if you set one,
    your Google account's email address, name and picture if you sign in with Google, and for each
    session the browser, the device, the IP address and the approximate place it came from. It sends
    your invitation and your sign-in codes. Its sign-in pages are at accounts.itinerarywatch.com.
  </li>
  <li>Google, if you sign in with Google, confirms to Clerk who you are.</li>
  <li>
    Amazon Web Services (AWS), in its us-east-2 region in Ohio, in the United States, runs
    ItineraryWatch's API and database, sends its emails through Amazon SES, and keeps its logs.
    While this instance's email sending is in Amazon SES's sandbox, the operator registers your
    email address with Amazon SES, which emails you once to confirm it.
  </li>
  <li>
    Cloudflare serves the web app's pages at itinerarywatch.com and runs the domain's DNS. It sees
    each request for a page, including your IP address; your calls to the API and to Clerk go to AWS
    and Clerk directly. It also receives email sent to the contact address below, and forwards it to
    the operator.
  </li>
</ul>
<p>
  The cruise lines see ItineraryWatch read each search, from AWS. Nothing that identifies you is
  sent to them.
</p>

<h2>Cookies and tracking</h2>
<p>
  ItineraryWatch sets no cookie of its own and tracks no one: it has no analytics and no
  advertising, and its pages load no script from anywhere but itinerarywatch.com. Your browser keeps
  a copy of the sailing histories you open until the next day's check, in its ordinary cache.
</p>
<p>
  Clerk sets the cookies it needs to keep you signed in, on itinerarywatch.com and on
  clerk.itinerarywatch.com, its own address. Clerk says they are required for sign-in to work, and
  that it does not use them to track you across websites. One of them, on itinerarywatch.com, holds
  a session token that lasts 60 seconds and is renewed while a page is open; it holds Clerk's id for
  you, your session's id and your email address. Your sign-in session itself is kept in a cookie on
  clerk.itinerarywatch.com that no page's script can read.
</p>

<h2>Emails</h2>
<p>
  Each watch's daily summary is sent to the watch's owner only, from summaries@itinerarywatch.com,
  on a day when one of its searches changed. Nothing is sent on a quiet day.
</p>

<h2>How long it is kept, and how it is removed</h2>
<ul>
  <li>
    Your watches are kept until you remove them. You can remove any of your watches yourself, and it
    is deleted at once. Its summaries' records are kept until your account is removed, and the
    searches' shared history stays.
  </li>
  <li>
    Your account is kept until you ask for it to be removed: ItineraryWatch has no way yet for you
    to remove it yourself. Ask at the contact address below, and the operator removes your account,
    your watches and their summaries' records, your account at Clerk, and your address's
    registration with Amazon SES.
  </li>
  <li>
    The database keeps backups for 35 days, so a removed record can stay in them for up to 35 days.
  </li>
  <li>
    The logs are kept for 30 days. They name records by their ids, and hold no email address, no
    search URL and no sign-in token.
  </li>
  <li>Searches and sailings' shared history are kept indefinitely.</li>
</ul>

<h2>How it is protected</h2>
<p>
  Every connection to the web app, the API and Clerk is encrypted, over HTTPS. The database is
  encrypted at rest by AWS. The API shows your account and your watches only to you, once Clerk has
  signed you in.
</p>

<h2>Contact</h2>
<p>
  For a question about this policy, or to ask for a copy of your records or for their removal, email
  privacy@itinerarywatch.com.
</p>

<h2>Changes</h2>
<p>
  Changes to this policy are posted on this page, with a new effective date. If a change affects how
  your email address or your information from Google is used, the operator emails you, and asks for
  your agreement, before it takes effect.
</p>
