# The site, for Coolify or anything else that runs containers. From the root of the repository:
#   docker build -f docs/Dockerfile -t oedess-site .
FROM node:22-alpine AS build
WORKDIR /src
COPY CHANGELOG.md ./
COPY assets ./assets
COPY docs ./docs
COPY tools/site.mjs ./tools/
# Where it will be seen, for the picture that goes with shared links.
ARG SITE_URL=https://oedess.pandeo.fr
RUN SITE_URL="$SITE_URL" node tools/site.mjs /site

FROM nginx:alpine
COPY docs/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /site /usr/share/nginx/html
EXPOSE 80
HEALTHCHECK --interval=30s --timeout=3s CMD wget -q -O /dev/null http://127.0.0.1/ || exit 1
