# Cutterance tutorial

This walkthrough uses the sample projects that ship with the app. It takes one short session and ends with an exported episode.

## 1. Start the app

From the repository folder:

```bash
npm install
npm run tauri dev
```

On Windows, use the same commands in PowerShell after the tools in [README.md](README.md) are installed.

## 2. Download the speech model

On the welcome screen, choose **Download speech model** if the English model is not already installed. The download happens once. After that, transcription works offline.

## 3. Open the first sample

Under **Try a sample**, open **The first cut**.

Cutterance copies the sample into Documents. Edits stay in that copy. The bundled sample does not change.

You should see a transcript, a filler list, a long pause, and a names suggestion.

## 4. Cut fillers

In **Review before cutting**:

1. Choose **Preview** next to a filler if you want to hear it first.
2. Choose **Cut** for that filler, or **Accept all**.

The cut words stay in the transcript with a strike-through. Select a cut word and choose **Restore** if you want it back.

## 5. Remove the long pause

In **Long pauses**, preview the pause, then cut it. Playback should skip that silence.

## 6. Fix the name

In **Name suggestions**, apply the correction from the misspelled name to **Cutterance**. This changes the transcript and captions. It does not change the recording.

## 7. Try the interview sample

Close the project, then open **Why local editing**.

1. Play the transcript and confirm the host and guest stay on separate tracks.
2. Turn on **Clean noise** for the guest.
3. Use **Hear original tracks** to compare before and after.
4. Rename a speaker if you want.

## 8. Export

Choose **Export** and save a WAV file. Cutterance also writes MP3, SRT, and VTT next to that WAV.

Open the SRT or VTT file and check that cut words are gone and the remaining captions follow the edited timing.

## 9. Confirm the save

Close the project. On the welcome screen, reopen it from **Recent projects**. The last cut, name fix, and speaker settings should still be there.

## 10. Edit your own recording

Choose **New episode** and pick one WAV, MP3, M4A, or FLAC file per speaker. Use one to four files. After transcription, edit the same way as the samples.

If a file is damaged, Cutterance shows an error and leaves the original recording unchanged.
