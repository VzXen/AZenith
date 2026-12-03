#!/bin/env bash

# Send the build document to Telegram with the newest changelog entry.
set -uo pipefail

file="$1"
workspace="${GITHUB_WORKSPACE:-$PWD}"
thumbnail="$workspace/logo.jpg"

if [ ! -f "$file" ]; then
	echo "error: File not found" >&2
	exit 1
fi

if [ -z "${BOT_TOKEN:-}" ] || [ -z "${CHAT_ID:-}" ]; then
	echo "error: BOT_TOKEN or CHAT_ID is not set" >&2
	exit 1
fi

escape_html() {
	sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

# Newest "## ..." section of changelog.md, without its heading.
changelog=""
changelog_file="$workspace/changelog.md"
if [ -f "$changelog_file" ]; then
	changelog=$(awk '
		/^## / { if (found) exit; found = 1 }
		found { print }
	' "$changelog_file" | sed -e '/^## /d' -e '/^### .*Changelog/d' -e 's/[[:space:]]*$//')
	# Trim leading/trailing blank lines and collapse runs of blank lines.
	changelog=$(printf '%s\n' "$changelog" | awk 'NF { blank = 0; print; next } { if (!blank++) print }')
fi

build_version=""
if [ -f "$workspace/version" ]; then
	build_version=$(tr -d '\n\r ' <"$workspace/version")
fi

module_name=""
if [ -f "$workspace/module.yaml" ]; then
	module_name=$(sed -n 's/^name:[[:space:]]*//p' "$workspace/module.yaml" | head -n1)
fi

title="${module_name:-${TITLE:-Stellarium}}"
if [ -n "$build_version" ]; then
	title+=" $build_version"
fi

head="<b>$(printf '%s' "$title" | escape_html)</b>
#ci_${VERSION:-unknown}"

# Link the exact commit first, then the workflow run on the next line.
commit_sha="${GITHUB_SHA:-}"
commit_url="${COMMIT_URL:-}"
if [ -n "${GITHUB_EVENT_PATH:-}" ] && [ -f "$GITHUB_EVENT_PATH" ] && command -v python3 >/dev/null 2>&1; then
	event_sha=$(python3 -c '
import json, os
with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as fh:
    data = json.load(fh)
pr = data.get("pull_request") or {}
sha = (pr.get("head") or {}).get("sha")
if not sha:
    sha = data.get("after") or (data.get("head_commit") or {}).get("id") or ""
print(sha)
')
	if [ -n "$event_sha" ]; then
		commit_sha="$event_sha"
	fi
fi
if [ -z "$commit_url" ] && [ -n "$commit_sha" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
	commit_url="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY}/commit/${commit_sha}"
fi

links=""
if [ -n "$commit_url" ]; then
	links+="<b><a href=\"$commit_url\">Commit</a></b>"
fi
if [ -n "${RUN_URL:-}" ]; then
	if [ -n "$links" ]; then
		links+=$'\n'
	fi
	links+="<b><a href=\"$RUN_URL\">Workflow run</a></b>"
fi
links_section=""
if [ -n "$links" ]; then
	links_section=$'\n\n'"$links"
fi

# Keep the commit body short; the changelog is the important part of the caption.
commit_section=""
if [ -n "${COMMIT_MESSAGE:-}" ]; then
	commit_raw="$COMMIT_MESSAGE"
	if [ "${#commit_raw}" -gt 120 ]; then
		commit_raw="${commit_raw:0:117}…"
	fi
	commit_section=$'\n\n<pre>'"$(printf '%s' "$commit_raw" | escape_html)"'</pre>'
fi

# Telegram rejects captions over 1024 characters. Reserve room for every fixed
# section, then trim the changelog to whatever remains. A margin covers HTML
# entity expansion.
caption_limit=1000
changelog_header=$'\n\n<b>Changelog</b>\n'
reserved=$(( ${#head} + ${#commit_section} + ${#links_section} + ${#changelog_header} + 24 ))
changelog_budget=$(( caption_limit - reserved ))
if [ "$changelog_budget" -lt 140 ]; then
	# Drop the commit body if it would starve the changelog.
	commit_section=""
	reserved=$(( ${#head} + ${#links_section} + ${#changelog_header} + 24 ))
	changelog_budget=$(( caption_limit - reserved ))
fi

escaped_changelog=""
if [ -n "$changelog" ] && [ "$changelog_budget" -gt 80 ]; then
	while IFS= read -r line; do
		escaped_line=$(printf '%s' "$line" | escape_html)
		candidate="$escaped_changelog"
		if [ -n "$candidate" ]; then
			candidate+=$'\n'
		fi
		candidate+="$escaped_line"
		if [ "${#candidate}" -gt "$changelog_budget" ]; then
			# Fill the remaining budget with a partial line instead of
			# dropping it whole. That keeps as much changelog visible as the
			# 1024-character caption limit allows.
			remaining=$(( changelog_budget - ${#escaped_changelog} ))
			if [ "$remaining" -gt 60 ]; then
				if [ -z "$escaped_changelog" ]; then
					escaped_changelog="${escaped_line:0:$((remaining - 1))}…"
				else
					escaped_changelog+=$'\n'"${escaped_line:0:$((remaining - 2))}…"
				fi
			elif [ -z "$escaped_changelog" ]; then
				escaped_changelog="${escaped_line:0:$((changelog_budget - 20))}…"
			else
				escaped_changelog+=$'\n… (truncated)'
			fi
			break
		fi
		escaped_changelog="$candidate"
	done <<<"$changelog"
fi

caption="$head"
if [ -n "$escaped_changelog" ]; then
	caption+="$changelog_header"
	caption+="$escaped_changelog"
fi
caption+="$commit_section"
caption+="$links_section"

response=$(curl -sS "https://api.telegram.org/bot${BOT_TOKEN}/sendDocument" \
	-F document=@"$file" \
	-F chat_id="$CHAT_ID" \
	-F "disable_web_page_preview=true" \
	-F "parse_mode=HTML" \
	-F thumb=@"$thumbnail" \
	--form-string "caption=$caption")

echo "$response"

if ! printf '%s' "$response" | grep -q '"ok":true'; then
	echo "error: Telegram rejected the upload" >&2
	exit 1
fi
