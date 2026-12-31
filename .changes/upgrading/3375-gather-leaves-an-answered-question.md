### `gather` leaves a question alone once you change its file

You could answer a question that `yidam gather` asked, in the file that the gather wrote. The next run
then proposed the question again, over your answer. Merging that proposal undid the answer, and no
message said so.

A gather now leaves such a file as it is, names it, and proposes the rest. It does so for the main
question and for each disagreement. The sha256 in the gather's receipts decides. So any change counts,
and one that a tool made counts too.

**To ask a question again**, remove its file, commit that, and run the gather again. For the file
`question/gather-peaks-c.yml` of the gather `peaks`:

```sh
git rm .yidam/corpus/question/gather-peaks-c.yml
git commit -m 'withdraw: ask gather-peaks-c again'
yidam gather peaks
```

**To find an answer that an earlier merge undid**, look at what each commit did to the file:

```sh
git log -p -m --first-parent -- .yidam/corpus/question/gather-peaks-c.yml
```

A receipt under `.yidam/runs/gather/` can now have the key `earlier_outputs`. It lists the files that
only earlier runs wrote. The JSON report has the new field `landed.left`, which lists the files a run
left alone.
