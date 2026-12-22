# Example lesson

The project here is invented. Copy the size and tone, not the content. This learner said they know Python and Django well; compare with what your own learner knows.

---

# Lesson 1: What happens to one uploaded photo?

**In one sentence:** the app stores a photo, then makes the small versions later, so the person uploading never waits for them.

**The journey:** Ana uploads `cat.jpg`, 4 MB.

1. **Check it.** The app looks at the size and the first few bytes to see if this is really an image. Anyone can rename a file to `.jpg`, so the name proves nothing. [upload.go:31](/projects/photos/upload.go:31)
2. **Store it and answer.** The original is saved, and Ana gets "done" straight away. No small version exists yet. [upload.go:58](/projects/photos/upload.go:58)
3. **Leave a note for later.** The app adds "resize photo 812" to a to-do list in the database. A separate worker reads that list, like a Python `queue.Queue` that survives a restart. [jobs.go:22](/projects/photos/jobs.go:22)

**The part to remember:** the photo and its to-do note are saved together, or not at all.

```go
tx := db.Begin()
tx.Save(photo)
tx.Save(ResizeJob{PhotoID: photo.ID})
tx.Commit()
```

[upload.go:58](/projects/photos/upload.go:58)

This is an ordinary database transaction, as with Django's `transaction.atomic()`. It covers only the database: the image file itself is already on disk.

**A decision you may not know you made:** if resizing fails three times, the app gives up without telling anyone. Ana would see a blank thumbnail forever. [jobs.go:70](/projects/photos/jobs.go:70)

*Left for later: how the worker avoids doing the same job twice.*

**Your turn:** the server loses power just after step 2. When it comes back, does Ana's photo get its small versions? Why?
