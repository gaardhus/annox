# Postmortem: Checkout outage on 3 November 2026

| Field    | Value                                 |
| -------- | ------------------------------------- |
| Severity | SEV-1                                 |
| Duration | 47 minutes (14:12–14:59 UTC)          |
| Impact   | About 9,400 failed checkouts          |
| Status   | Draft, in review                      |

## Summary

On 3 November, checkout failed for every customer for 47 minutes. A
configuration change lowered the database connection pool from 200 to 20
connections, and the checkout service ran out of connections as soon as
afternoon traffic picked up. The on-call engineer rolled the change back,
and checkout recovered within two minutes.

## Timeline

All times are UTC.

- **14:05** The pool change is deployed as part of a routine config release.
- **14:12** Checkout error rate passes 50%. The `CheckoutErrors` alert fires.
- **14:19** The on-call engineer acknowledges the page and starts
  investigating the payment provider, which had an incident the week before;
  nothing on the dashboard pointed at the database.
- **14:41** The payment provider confirms that their systems are healthy.
- **14:52** A second engineer notices `pool exhausted` errors in the
  checkout logs.
- **14:57** The config release is rolled back.
- **14:59** Error rate returns to normal.

## Root cause

The pool size is set in `checkout.yaml`:

```yaml
database:
  pool_size: 20   # was 200
  timeout_ms: 5000
```

The value was changed by mistake while editing the timeout on the line below
it, and the diff was approved without anyone noticing. Bob should have caught
this in review. Nothing checks that the pool size is sane before a deploy.

## What went well

- The alert fired within seven minutes of the deploy.
- Rolling back took two minutes once the cause was known.

## What went wrong

- It took 40 minutes to find the cause, because the investigation started
  with the payment provider instead of with recent changes.
- The config release contained 23 unrelated changes, so the pool change was
  easy to miss.
- No dashboard shows connection pool usage.

## Action items

1. Add a validation step to the config release that rejects a pool size
   below 100 or above 1,000.
2. Add connection pool usage to the checkout dashboard.
3. Add "check recent deploys" as the first step of the checkout runbook.
4. Split config releases so that each one contains at most five changes.
