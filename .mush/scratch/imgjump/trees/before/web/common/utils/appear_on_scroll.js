// Create the observer
const observer = new IntersectionObserver(entries => {
    entries.forEach(entry => {
        if (entry.isIntersecting) {
            entry.target.classList.add('visible');
        } else {
            // entry.target.classList.remove('visible');
        }
    });
});



function observe_all() {
// Tell the observer which elements to track
document.querySelectorAll('.when-visible').forEach(e => {
    observer.observe(e)
})
}
observe_all()

export default observe_all;