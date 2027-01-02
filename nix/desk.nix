# Where the console leaves its requests to a publisher, and reads its state.
# What is left there belongs to the group of the publisher, which reads it.
{ lib, hasExecutor }: base: publisher: [
  "d ${base}/desk 0755 ${publisher} ${publisher} -"
  "d ${base}/desk/done 0755 ${publisher} ${publisher} -"
] ++ lib.optional hasExecutor "d ${base}/desk/drafts 2770 nidril ${publisher} -" ++ [
  "d ${base}/desk/inbox 0770 ${if hasExecutor then "nidril" else publisher} ${publisher} -"
]
