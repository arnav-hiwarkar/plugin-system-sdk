# Four starting collections

Choose this folder in the plugin library. **First Light** has two color treatments and a template editor for all three apps. **Motion Desk** offers animation tools in EffectCraft. **Cut Room** targets FilmCraft and **Print Lab** targets PhotoCraft. Search for a collection title and open a single entry in the suggested menu. Every entry starts Off. Each must have its own eligible selection and approval.

For a short first task, bind GuestCard to a template with an editable headline and badge. Change the headline, preview, apply, then undo once. Choosing a different suite entry starts a new review. Keep the original files for future edits. A saved document does not grant future access.

The ordered inputs below are the editable build lists. Edit each member's adjacent JSON in a separate author folder, give your copies new IDs, pack them and use the updated paths. Build from the SDK root into new files.

```sh
craft-ext suite pack studio.example.firstlight "First Light" FirstLight.craftplugin examples/recipes/Aureole.craftplugin examples/recipes/Chromapath.craftplugin examples/cards/GuestCard.craftplugin
craft-ext suite pack studio.example.motiondesk "Motion Desk" MotionDesk.craftplugin examples/recipes/GlideKeys.craftplugin examples/tools/PinFollow.craftplugin examples/tools/Crosswind.craftplugin
craft-ext suite pack studio.example.cutroom "Cut Room" CutRoom.craftplugin examples/tools/WindowSweep.craftplugin examples/recipes/PodcastPace.craftplugin examples/tools/VoiceLift.craftplugin
craft-ext suite pack studio.example.printlab "Print Lab" PrintLab.craftplugin examples/tools/BrightPlate.craftplugin examples/tools/ToneSplit.craftplugin examples/tools/MintIslands.craftplugin
```
