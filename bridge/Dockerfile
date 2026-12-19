# Build: docker build -t factorio-bridge bridge/
FROM golang:1.27-alpine AS build
WORKDIR /src
COPY . .
RUN CGO_ENABLED=0 go build -o /bridge .

FROM gcr.io/distroless/static
COPY --from=build /bridge /bridge
ENTRYPOINT ["/bridge"]
