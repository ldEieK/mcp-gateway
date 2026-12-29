export default function Loading() {
  return (
    <div className="px-4 sm:px-6 pt-6 pb-8 space-y-6 animate-pulse">
      <div className="grid grid-cols-2 md:grid-cols-4 gap-3 sm:gap-4 lg:gap-6">
        {[0, 1, 2, 3].map((i) => (
          <div key={i} className="glass rounded-2xl h-28 bg-white/[0.04]" />
        ))}
      </div>
      <div className="glass rounded-2xl h-14 bg-white/[0.04]" />
      <div className="glass rounded-2xl h-64 bg-white/[0.04]" />
    </div>
  )
}
