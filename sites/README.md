# The public sites

Each library can have a site at `NAME.forgo.software`, deployed from here to
[Cloudflare Workers static
assets](https://developers.cloudflare.com/workers/static-assets/): files
only, no code runs. [`sites.toml`](sites.toml) names the ones that are
public. For now they show only their library's name.

## See one before anyone else does

```bash
sites/sites.sh show yaml    # then open the address it prints
```

This serves the files that would be deployed, with their security headers
and 404 page, in Cloudflare's own runtime on your computer. Nothing is
deployed. It needs Node 22 or later.

`sites/sites.sh changes` shows how the sites differ from what is public now,
`sites/sites.sh check` tries a deployment without sending it, and
`sites/sites.sh verify` says whether the public sites are what is in
`target/sites`.

## From a change to the public

1. **Look** at it with `show`.
2. **Pull request.** The Sites workflow makes the sites, and its summary shows
   what would change for the public, as a diff. It makes the commit last
   deployed again to compare with. The first 200 lines of each site's are
   shown; the `sites` artifact has the whole of it, and the files. Nothing is
   deployed, by a merge either.
3. **Start** the Sites workflow on `main` (Actions, Sites, Run workflow). It
   compares again, and waits if any site changed. If none did, it ends there.
4. **Approve** the `sites` environment, after a look at that run's summary.
   Only the sites that changed are sent, exactly as approved, and the
   workflow then checks that each serves its pages byte for byte.

To go back, choose an earlier version in Cloudflare's dashboard (Workers &
Pages, `forgo-rust-NAME`, Deployments), then revert the change here. GitHub
doesn't know about that, so start the next deployment with "Deploy every
site" ticked.

To take a site down, delete its Worker there and its name from `sites.toml`;
removing the name alone leaves it up.

## What keeps private things private

- Only sites named in `sites.toml` are made, from templates in
  `crates/forgo_docs/assets/site/`, not from whatever is in a directory.
- `cargo x docs --sites` refuses to write a site with anything that looks
  like a secret, an email address, a home directory's path or a
  `workers.dev` address in it, or, on your computer, your git name or email
  address. It's a net, not a proof: the review is what decides.
- The Workers have no `workers.dev` or preview address, as those contain the
  Cloudflare account's name, and this repository's logs are public.
- The pages ask search engines not to list them, until they say something.

## What keeps the deployment safe

- Cloudflare's token is a secret of the `sites` environment, which only
  `main` may use, once approved. No pull request can reach it.
- The job with the token compiles nothing: it sends the files the job before
  made.
- The workflow's actions are pinned to commits, and Cloudflare's tool to a
  lockfile, installed without its scripts.

## Setting it up (once)

Before the workflow is first started, as GitHub makes an environment that
doesn't exist yet with no protection. In Settings, Environments, New
environment, `sites`:

1. Required reviewers: yourself.
2. Deployment branches: selected branches, `main`.
3. Environment secrets: `CLOUDFLARE_ACCOUNT_ID`, and `CLOUDFLARE_API_TOKEN`,
   a token made for this repository alone (Cloudflare's "Edit Cloudflare
   Workers" template, limited to this account and the `forgo.software`
   zone, with an end date).
