# App Store listing

Draft answers for App Store Connect.

- **Name** (30 characters at most): Light Cricket
- **Subtitle** (30 at most): Offline batting, no ads
- **Category**: Games, Sports
- **Price**: Free
- **Privacy**: Data Not Collected
- **Encryption**: none beyond what iOS provides; `Info.plist` already says so
- **Release**: manual, after approval

## Keywords (100 characters at most)

batting,batsman,bowler,wicket,innings,stadium,overs,spin,chase,bat,ball,sport,no wifi,pace,3D

## Description

Take guard in a packed stadium and chase the target down. No Wi-Fi needed, and no ads.

Light Cricket puts you behind the bat. Watch the bowler run in, pick the line, and tap as the marker crosses the green. Time it well and it races to the boundary. Get it wrong and you could be walking back.

- Bat in first person, with replays of the big moments
- Face five bowlers: an opening quick, a swing bowler, a seamer, an off-spinner and a leg-spinner
- Choose from eight countries, and bat left- or right-handed
- Tap to hit, or pull the bat back and let go
- Play two or five overs on Easy, Medium or Hard
- Pass the phone for a two-player match
- Beat your best score at each level and length

Play anywhere: on a plane, on the train, with no signal. There are no ads, no purchases and no account.

## Review notes

Light Cricket is a complete 3D game. All of its code and assets are inside the app, and it can be played from start to finish in airplane mode. It needs no account and collects no data.

To play: tap Play, then tap Hit as the marker on the slider crosses the green band. Medium and Hard have Left and Right buttons instead. Batting can also be set to Pull (Advanced) in the menu: press on the field, pull down, and let go as the marker crosses the green.

The app gives haptic feedback when the ball meets the bat, the pads or the stumps, and keeps the player's choices and best scores between launches.

The country names only label the sides. The game is not affiliated with any cricket board or tournament, and it shows no real players, teams' logos or sponsors.

## Screenshots

`screenshots/`, in order, for the 6.9-inch iPhone (1320 x 2868). App Store Connect scales them for smaller phones. They are the app's own page, captured in Chrome at that phone's size and safe areas, because the simulator draws the grass too dark.

## Links

- **Support URL**: https://andrewyao.app/cricket/app/
- **Privacy policy URL**: https://andrewyao.app/cricket/app/#privacy

The page is `ios/site/index.html`. `scripts/deploy-web.sh` copies it into the site repo. It must be live before the app is submitted.
