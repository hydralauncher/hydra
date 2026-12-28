interface MarqueeSceneProps {
  urls: readonly string[];
  isActive: boolean;
}

export function MarqueeScene({ urls, isActive }: Readonly<MarqueeSceneProps>) {
  const columns = [0, 1].map((column) =>
    urls.filter((_, index) => index % 2 === column)
  );

  return (
    <div className="shop-scene shop-scene--marquee" data-active={isActive}>
      {columns.map((column, index) => (
        <div key={index} className="shop-scene__column">
          {[...column, ...column].map((url, position) => (
            <img
              key={`${url}:${position}`}
              src={url}
              alt=""
              draggable={false}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
