# Example lesson

The project here is invented. Copy the size and tone, not the content. This learner said they know Python and Django well; compare with what your own learner knows.

---

# Lesson 1: What happens to one uploaded photo?

**In one sentence:** this project keeps people's photos and shows them quickly, in whatever size a page needs.

**The whole picture:**

```mermaid
flowchart TD
  S["Website"] -->|"photos"| K["Photo store"]
  S -->|"work for later"| L["To-do list"]
  L -->|"next photo"| W["Worker"]
  W -->|"small versions"| K
  click S "/projects/photos/upload.go:12"
  click K "/projects/photos/store.go:9"
  click L "/projects/photos/jobs.go:14"
  click W "/projects/photos/worker.go:20"
```

- **Website:** takes photos from people and shows them.
- **Photo store:** keeps every photo, in all its sizes.
- **To-do list:** remembers work that can wait, also after a restart.
- **Worker:** does that work, so that nobody has to wait for it.

**The journey:** Ana uploads `cat.jpg`, 4 MB.

1. **Check it.** The website looks at the size and the first few bytes to see if this is really an image. Anyone can rename a file to `.jpg`, so the name proves nothing. [upload.go:31](/projects/photos/upload.go:31)
2. **Store it and answer.** The original goes to the photo store, and Ana gets "done" straight away. No small version exists yet. [upload.go:58](/projects/photos/upload.go:58)
3. **Leave a note for later.** The website adds "resize photo 812" to the to-do list, which is a table in the database. The worker finds it there and makes the small versions. It works like a Python `queue.Queue` that survives a restart. [jobs.go:22](/projects/photos/jobs.go:22)

**The part to remember:** the photo and its to-do note are saved together, or not at all. So no photo is ever forgotten. [upload.go:58](/projects/photos/upload.go:58)

This is an ordinary database transaction, as with Django's `transaction.atomic()`. It covers only the database: the image file itself is already on disk.

*Left for later: how the worker avoids doing the same job twice, and what happens when a photo can't be resized.*

**Your turn:** a new colleague looks at step 2 and says: "We tell Ana it's done, but there are no small versions yet. What if we just forget about them?" What would you tell them?

---

Lesson 2 of the same course would begin like this, and then go on with its journey:

# Lesson 2: What does the worker do with a photo?

**Before we start:** why doesn't Ana have to wait until the small versions of her photo are there? Answer in your head or here, then read on.

**Where we are:** at the worker, which takes the next photo from the to-do list.

**In one sentence:** the worker makes the small versions of one waiting photo after another, so that the website is free for the next visitor.
