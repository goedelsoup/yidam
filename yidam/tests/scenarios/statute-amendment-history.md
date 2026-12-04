---
id: statute-amendment-history
domain: How Acts of the UK Parliament change over time — enacted text, amendments, repeals, and the dates they take effect
central_question: What did a given provision say on a given date, and which amendment, made by which instrument, made it say that?
seed_concepts:
  - name: provision
    hint: A numbered unit of an Act that people cite, quote and argue about
  - name: amendment
    hint: A change to the wording of a provision, made by a later instrument
  - name: commencement
    hint: The point at which a change takes legal effect
  - name: consolidated text
    hint: The wording of a provision as a reader finds it, with amendments applied
good_bootstrap_looks_like: >
  The ontology gives time its own structure. An amendment and a commencement are nodes that carry
  their own instrument and their own dates, and the wording of a provision on a given date is
  something the corpus can derive from them, not a "current text" property stored on a provision or
  an Act node; "amends" is not a bare edge between two Acts, and the date an instrument was passed
  is not conflated with the date its change took effect. Seeded nodes name the actual instrument and
  section they are about, and a date or an amendment the seed material does not support carries the
  [open] tag rather than a plausible value; the genesis message names one specific relationship,
  such as which amendment changed which provision.
---
